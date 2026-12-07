use std::{
    collections::{BTreeSet, HashMap},
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use anstream::{AutoStream, ColorChoice as StreamChoice};
use anstyle::{AnsiColor, Style as Paint};
use parking_lot::Mutex;
use rayon::prelude::*;

use crate::{
    Context, FileKind, LineSet, Style,
    cli::{Cli, ColorChoice, MessageFormat},
    config::{Layer, Options, Resolver, WildcardImports, import::import_file},
    dependencies::{Jdk, Library, Repositories, project_dir},
    error::{Error, Result},
    format_file_with,
    git::{ChangedFiles, Repository},
    java::{
        index::{AnnotationIndex, source_root},
        packages::{Packages, SourceTypes, related_roots},
    },
};

pub const IGNORE_FILE: &str = ".java-formatter-ignore";
const STACK_SIZE: usize = 256 * 1024 * 1024;
const DEFAULT_STDIN_PATH: &str = "Stdin.java";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Write,
    Check,
    Diff,
}

type ScopeKey = (PathBuf, Option<PathBuf>);

#[derive(Debug)]
struct Wanted {
    path: PathBuf,
    root: PathBuf,
    project: Option<PathBuf>,
    annotations: bool,
    dependency_annotations: bool,
    wildcards: bool,
}

#[derive(Debug, Default)]
struct Indexes {
    roots: HashMap<PathBuf, PathBuf>,
    built: HashMap<PathBuf, AnnotationIndex>,
    projects: HashMap<PathBuf, PathBuf>,
    libraries: HashMap<PathBuf, Arc<Library>>,
    scopes: HashMap<PathBuf, ScopeKey>,
    packages: HashMap<ScopeKey, Packages>,
    empty: AnnotationIndex,
}

impl Indexes {
    fn build(files: &[PathBuf], resolver: &Resolver) -> Self {
        let wanted: Vec<Wanted> = files
            .par_iter()
            .filter_map(|path| {
                let style = resolver.style(path).ok()?;
                let annotations = wants_index(path, &style);
                let wildcards = wants_packages(path, &style);

                if !annotations && !wildcards {
                    return None;
                }

                let source = fs::read_to_string(path).ok()?;
                let dependency_annotations = annotations && style.java.dependency_annotations;
                let project = (dependency_annotations || wildcards)
                    .then(|| project_dir(path))
                    .flatten();

                Some(Wanted {
                    path: path.clone(),
                    root: source_root(path, &source),
                    project,
                    annotations,
                    dependency_annotations,
                    wildcards,
                })
            })
            .collect();
        let roots: HashMap<PathBuf, PathBuf> = wanted
            .iter()
            .filter(|wanted| wanted.annotations)
            .map(|wanted| (wanted.path.clone(), wanted.root.clone()))
            .collect();
        let projects: HashMap<PathBuf, PathBuf> = wanted
            .iter()
            .filter(|wanted| wanted.dependency_annotations)
            .filter_map(|wanted| Some((wanted.path.clone(), wanted.project.clone()?)))
            .collect();
        let scopes: HashMap<PathBuf, ScopeKey> = wanted
            .iter()
            .filter(|wanted| wanted.wildcards)
            .map(|wanted| {
                (
                    wanted.path.clone(),
                    (wanted.root.clone(), wanted.project.clone()),
                )
            })
            .collect();
        let distinct: BTreeSet<&PathBuf> = roots.values().collect();
        let built = distinct
            .into_par_iter()
            .map(|root| (root.clone(), AnnotationIndex::build(root)))
            .collect();
        let repositories = Repositories::from_env();

        let distinct: BTreeSet<&PathBuf> = projects
            .values()
            .chain(scopes.values().filter_map(|(_, project)| project.as_ref()))
            .collect();

        let libraries: HashMap<PathBuf, Arc<Library>> = distinct
            .into_par_iter()
            .map(|project| {
                (
                    project.clone(),
                    Arc::new(Library::for_project(project, &repositories)),
                )
            })
            .collect();
        let packages = build_packages(scopes.values().collect(), &libraries);

        Self {
            roots,
            built,
            projects,
            libraries,
            scopes,
            packages,
            empty: AnnotationIndex::default(),
        }
    }

    fn context(&self, path: &Path, allow_errors: bool) -> Context<'_> {
        Context {
            annotations: self
                .roots
                .get(path)
                .and_then(|root| self.built.get(root))
                .unwrap_or(&self.empty),
            library: self
                .projects
                .get(path)
                .and_then(|project| self.libraries.get(project))
                .map(Arc::as_ref),
            packages: self.scopes.get(path).and_then(|key| self.packages.get(key)),
            allow_errors,
            lines: None,
        }
    }
}

fn build_packages(
    keys: BTreeSet<&ScopeKey>,
    libraries: &HashMap<PathBuf, Arc<Library>>,
) -> HashMap<ScopeKey, Packages> {
    if keys.is_empty() {
        return HashMap::new();
    }

    let jdk = Jdk::locate().map(Arc::new);
    let related: HashMap<&PathBuf, _> = keys
        .iter()
        .map(|(root, _)| (root, related_roots(root)))
        .collect();
    let directories: BTreeSet<&PathBuf> = related
        .values()
        .flat_map(|related| related.roots.iter().map(|(dir, _)| dir))
        .collect();
    let scans: HashMap<PathBuf, Arc<SourceTypes>> = directories
        .into_par_iter()
        .map(|dir| (dir.clone(), Arc::new(SourceTypes::scan(dir))))
        .collect();

    keys.into_iter()
        .map(|key| {
            let (root, project) = key;
            let related = &related[root];
            let sources = related
                .roots
                .iter()
                .filter_map(|(dir, reach)| Some((Arc::clone(scans.get(dir)?), *reach)))
                .collect();
            let library = project
                .as_ref()
                .and_then(|project| libraries.get(project))
                .cloned();

            (
                key.clone(),
                Packages::new(sources, library, jdk.clone(), related.foreign),
            )
        })
        .collect()
}

fn wants_index(path: &Path, style: &Style) -> bool {
    style.java.sort_annotation_elements && FileKind::detect(path) == Some(FileKind::Java)
}

fn wants_packages(path: &Path, style: &Style) -> bool {
    style.java.wildcard_imports != WildcardImports::Preserve
        && FileKind::detect(path) == Some(FileKind::Java)
}

#[derive(Debug)]
enum Change {
    Unchanged,
    Changed { original: String, formatted: String },
}

#[derive(Debug, Default)]
pub struct Summary {
    pub changed: usize,
    pub errors: usize,
}

impl Summary {
    pub fn exit_code(&self, reporting: bool) -> i32 {
        if self.errors > 0 {
            2
        } else {
            i32::from(reporting && self.changed > 0)
        }
    }
}

pub fn run(cli: &Cli) -> i32 {
    let mut out = AutoStream::new(io::stdout(), stream_choice(cli.color));
    let mut err = AutoStream::new(io::stderr(), stream_choice(cli.color));

    match execute(cli, &mut out, &mut err) {
        Ok(code) => code,
        Err(error) => {
            report_error(&mut err, cli.message_format, &error);
            2
        }
    }
}

fn stream_choice(choice: ColorChoice) -> StreamChoice {
    match choice {
        ColorChoice::Auto => StreamChoice::Auto,
        ColorChoice::Always => StreamChoice::Always,
        ColorChoice::Never => StreamChoice::Never,
    }
}

fn execute(cli: &Cli, out: &mut AutoStream<io::Stdout>, err: &mut impl Write) -> Result<i32> {
    if let Some(file) = &cli.import_style {
        let imported = import_file(file)?;

        out.write_all(imported.toml().as_bytes())
            .map_err(Error::Stdout)?;

        let _ = err.write_all(imported.report().as_bytes());

        return Ok(0);
    }

    let resolver = Resolver::new(options(cli)?)?;

    if let Some(file) = &cli.print_config {
        let settings = resolver.resolve(file)?;

        out.write_all(settings.render().as_bytes())
            .map_err(Error::Stdout)?;
        return Ok(0);
    }

    let mode = if cli.check {
        Mode::Check
    } else if cli.diff {
        Mode::Diff
    } else {
        Mode::Write
    };

    let explicit = (!cli.lines.is_empty()).then(|| LineSet::new(cli.lines.iter().copied()));

    if cli.stdin {
        return stdin(cli, &resolver, mode, explicit.as_ref(), out);
    }
    if explicit.is_some() && (cli.paths.len() != 1 || cli.paths[0].is_dir()) {
        return Err(Error::LinesNeedOneFile {
            paths: cli.paths.clone(),
        });
    }

    let changed = changed_files(cli)?;
    let mut files = collect(&cli.paths, cli.no_ignore)?;

    if let Some(changed) = &changed {
        changed.retain(&mut files);
    }

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(cli.jobs.unwrap_or(0))
        .stack_size(STACK_SIZE)
        .build()?;

    let outcomes: Vec<(PathBuf, Result<Change>)> = pool.install(|| {
        let indexes = Indexes::build(&files, &resolver);

        files
            .par_iter()
            .map(|path| {
                let lines = explicit
                    .as_ref()
                    .or_else(|| changed.as_ref().and_then(|changed| changed.lines_of(path)));
                let context = Context {
                    lines,
                    ..indexes.context(path, cli.allow_errors)
                };
                (path.clone(), process(path, &resolver, mode, &context))
            })
            .collect()
    });

    let mut summary = Summary::default();

    for (path, outcome) in outcomes {
        match outcome {
            Ok(Change::Unchanged) => report_status(out, cli, &path, "unchanged")?,
            Ok(Change::Changed {
                original,
                formatted,
            }) => {
                summary.changed += 1;
                match mode {
                    Mode::Diff => print_diff(out, cli, &path, &original, &formatted)?,
                    Mode::Check => report_status(out, cli, &path, "would-reformat")?,
                    Mode::Write => report_status(out, cli, &path, "reformatted")?,
                }
            }
            Err(error) => {
                summary.errors += 1;
                report_error(err, cli.message_format, &error);
            }
        }
    }
    Ok(summary.exit_code(mode != Mode::Write))
}

fn changed_files(cli: &Cli) -> Result<Option<ChangedFiles>> {
    let Some(baseline) = cli.baseline() else {
        return Ok(None);
    };
    let dir = env::current_dir().map_err(|source| Error::io(".", source))?;
    let repository = Repository::discover(&dir)?;

    if cli.git_diff {
        repository.changed_lines(&baseline).map(Some)
    } else {
        repository.changed_files(&baseline).map(Some)
    }
}

fn options(cli: &Cli) -> Result<Options> {
    let mut layer = Layer::new("command line");

    if let Some(preset) = &cli.preset {
        layer.set("preset", preset)?;
    }
    for argument in &cli.settings {
        let (key, value) = argument
            .split_once('=')
            .ok_or_else(|| Error::MalformedSetArgument {
                argument: argument.clone(),
            })?;

        layer.set(key.trim(), value)?;
    }
    Options::from_process(cli.no_config, cli.config_file.clone(), layer)
}

fn stdin(
    cli: &Cli,
    resolver: &Resolver,
    mode: Mode,
    lines: Option<&LineSet>,
    out: &mut AutoStream<io::Stdout>,
) -> Result<i32> {
    let mut source = String::new();

    io::stdin()
        .read_to_string(&mut source)
        .map_err(Error::Stdin)?;

    let path = cli
        .stdin_filepath
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_STDIN_PATH));
    let kind = FileKind::detect(&path).unwrap_or(FileKind::Java);
    let style = resolver.style(&path)?;

    let sorts_elements = kind == FileKind::Java && style.java.sort_annotation_elements;
    let wildcards = kind == FileKind::Java && wants_packages(&path, &style);

    let pool = (sorts_elements || wildcards)
        .then(|| {
            rayon::ThreadPoolBuilder::new()
                .stack_size(STACK_SIZE)
                .build()
        })
        .transpose()?;
    let root = pool
        .as_ref()
        .map_or_else(PathBuf::new, |_| source_root(&path, &source));

    let index = match &pool {
        Some(pool) if sorts_elements => pool.install(|| AnnotationIndex::build(&root)),
        _ => AnnotationIndex::default(),
    };
    let project = (sorts_elements && style.java.dependency_annotations || wildcards)
        .then(|| project_dir(&path))
        .flatten();
    let libraries: HashMap<PathBuf, Arc<Library>> = project
        .iter()
        .map(|project| {
            (
                project.clone(),
                Arc::new(Library::for_project(project, &Repositories::from_env())),
            )
        })
        .collect();
    let library = (sorts_elements && style.java.dependency_annotations)
        .then(|| project.as_ref().and_then(|project| libraries.get(project)))
        .flatten();
    let key = (root, project.clone());

    let packages = match &pool {
        Some(pool) if wildcards => {
            pool.install(|| build_packages(BTreeSet::from([&key]), &libraries))
        }
        _ => HashMap::new(),
    };

    let context = Context {
        annotations: &index,
        library: library.map(Arc::as_ref),
        packages: packages.get(&key),
        allow_errors: cli.allow_errors,
        lines,
    };
    let formatted = format_file_with(kind, &source, &style, &path, &context)?;
    let changed = formatted != source;

    match mode {
        Mode::Write => write_raw(out, formatted.as_bytes())?,
        Mode::Diff if changed => print_diff(out, cli, &path, &source, &formatted)?,
        Mode::Diff | Mode::Check => {}
    }
    Ok(i32::from(changed && mode != Mode::Write))
}

pub fn collect(paths: &[PathBuf], no_ignore: bool) -> Result<Vec<PathBuf>> {
    let mut explicit = Vec::new();
    let mut roots = Vec::new();

    for path in paths {
        if path.is_file() {
            if FileKind::detect(path).is_none() {
                return Err(Error::UnsupportedFile { path: path.clone() });
            }
            explicit.push(path.clone());
        } else if path.is_dir() {
            roots.push(path.clone());
        } else {
            return Err(Error::io(
                path,
                io::Error::new(io::ErrorKind::NotFound, "no such file or directory"),
            ));
        }
    }

    let found = Mutex::new(Vec::new());
    let failure: Mutex<Option<ignore::Error>> = Mutex::new(None);

    if let Some((first, rest)) = roots.split_first() {
        let mut builder = ignore::WalkBuilder::new(first);

        for root in rest {
            builder.add(root);
        }
        if !no_ignore {
            builder.add_custom_ignore_filename(IGNORE_FILE);
        }
        builder
            .git_ignore(!no_ignore)
            .git_global(!no_ignore)
            .git_exclude(!no_ignore)
            .ignore(!no_ignore)
            .require_git(false);
        builder.build_parallel().run(|| {
            Box::new(|entry| {
                match entry {
                    Ok(entry) => {
                        let is_file = entry.file_type().is_some_and(|kind| kind.is_file());
                        if is_file && FileKind::detect(entry.path()).is_some() {
                            found.lock().push(entry.into_path());
                        }
                    }
                    Err(error) => {
                        failure.lock().get_or_insert(error);
                    }
                }
                ignore::WalkState::Continue
            })
        });
    }
    if let Some(error) = failure.into_inner() {
        return Err(error.into());
    }

    let mut files = found.into_inner();

    files.extend(explicit);
    files.sort();
    files.dedup();
    Ok(files)
}

fn process(path: &Path, resolver: &Resolver, mode: Mode, context: &Context<'_>) -> Result<Change> {
    let bytes = fs::read(path).map_err(|source| Error::io(path, source))?;
    let original = String::from_utf8(bytes).map_err(|_| Error::InvalidUtf8 {
        path: path.to_path_buf(),
    })?;
    let kind = FileKind::detect(path).ok_or_else(|| Error::UnsupportedFile {
        path: path.to_path_buf(),
    })?;
    let style = resolver.style(path)?;

    let formatted = format_file_with(kind, &original, &style, path, context)?;

    if formatted == original {
        return Ok(Change::Unchanged);
    }
    if mode == Mode::Write {
        write_atomically(path, &formatted)?;
    }
    Ok(Change::Changed {
        original,
        formatted,
    })
}

fn write_atomically(path: &Path, contents: &str) -> Result<()> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let permissions = fs::metadata(path)
        .map_err(|source| Error::io(path, source))?
        .permissions();
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|source| Error::io(dir, source))?;

    temp.write_all(contents.as_bytes())
        .map_err(|source| Error::io(temp.path(), source))?;
    fs::set_permissions(temp.path(), permissions).map_err(|source| Error::io(path, source))?;
    temp.persist(path)
        .map_err(|error| Error::io(path, error.error))?;
    Ok(())
}

fn report_status(out: &mut impl Write, cli: &Cli, path: &Path, status: &str) -> Result<()> {
    if cli.message_format == MessageFormat::Json {
        let line = serde_json::json!({ "path": path, "status": status });

        writeln!(out, "{line}").map_err(Error::Stdout)?;
        return Ok(());
    }
    if cli.quiet || status == "unchanged" {
        return Ok(());
    }

    let label = match status {
        "would-reformat" => "Would reformat",
        _ => "Reformatted",
    };
    writeln!(out, "{label}: {}", path.display()).map_err(Error::Stdout)
}

fn print_diff(
    out: &mut AutoStream<io::Stdout>,
    cli: &Cli,
    path: &Path,
    original: &str,
    formatted: &str,
) -> Result<()> {
    let name = path.display().to_string();
    let diff = similar::TextDiff::from_lines(original, formatted);

    let rendered = diff
        .unified_diff()
        .context_radius(3)
        .header(&name, &name)
        .to_string();

    if cli.message_format == MessageFormat::Json {
        let line =
            serde_json::json!({ "path": path, "status": "would-reformat", "diff": rendered });

        writeln!(out, "{line}").map_err(Error::Stdout)?;
        return Ok(());
    }

    let removed = Paint::new().fg_color(Some(AnsiColor::Red.into()));
    let added = Paint::new().fg_color(Some(AnsiColor::Green.into()));
    let hunk = Paint::new().fg_color(Some(AnsiColor::Cyan.into()));

    for line in rendered.lines() {
        let paint = if line.starts_with("---") || line.starts_with("+++") {
            Paint::new().bold()
        } else if line.starts_with('-') {
            removed
        } else if line.starts_with('+') {
            added
        } else if line.starts_with("@@") {
            hunk
        } else {
            Paint::new()
        };

        write!(out, "{paint}").map_err(Error::Stdout)?;
        write_raw(out, line.as_bytes())?;
        writeln!(out, "{paint:#}").map_err(Error::Stdout)?;
    }
    Ok(())
}

fn write_raw(out: &AutoStream<io::Stdout>, bytes: &[u8]) -> Result<()> {
    let mut raw = out.as_inner();

    raw.write_all(bytes).map_err(Error::Stdout)
}

fn report_error(err: &mut impl Write, format: MessageFormat, error: &Error) {
    let written = if format == MessageFormat::Json {
        let line = serde_json::json!({ "status": "error", "code": error.code(), "message": error.to_string() });
        writeln!(err, "{line}")
    } else {
        let paint = Paint::new().bold().fg_color(Some(AnsiColor::Red.into()));
        writeln!(err, "{paint}error{paint:#}: {error}")
    };
    let _ = written;
}
