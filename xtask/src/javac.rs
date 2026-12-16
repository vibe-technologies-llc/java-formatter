use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    env,
    ffi::OsString,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    process::Command,
};

use java_formatter::java::index::source_root;
use rayon::prelude::*;
use tempfile::TempDir;
use walkdir::WalkDir;

use crate::error::Error;

const JAVAC: &str = "javac";
const JAVAC_FLAGS: [&str; 10] = [
    "-g:none",
    "-proc:none",
    "-implicit:none",
    "-nowarn",
    "-XDsuppressNotes",
    "-Xlint:none",
    "-Xmaxerrs",
    "1000000",
    "-encoding",
    "UTF-8",
];
const MODULE_INFO: &str = "module-info.java";
const ERROR_MARKER: &str = ": error:";
const MAX_ROUNDS: usize = 32;
const EXCERPT_LINES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Skipped,
    Identical,
    Compiles,
    DoesNotCompile,
    ClassFilesDiffer,
}

#[derive(Debug)]
pub struct Staged {
    pub path: PathBuf,
    pub copy: PathBuf,
    root: PathBuf,
    copy_root: PathBuf,
    relative: PathBuf,
    class_stem: String,
}

#[derive(Clone, Copy)]
enum Side<'a> {
    Original(&'a Path),
    Formatted,
}

impl Side<'_> {
    fn input(self, file: &Staged) -> PathBuf {
        match self {
            Side::Original(shadow) => shadow.join(&file.relative),
            Side::Formatted => file.copy.clone(),
        }
    }
}

#[derive(Debug)]
pub struct Javac {
    classpath: Option<OsString>,
    scratch: TempDir,
}

impl Javac {
    pub fn new(classpath: Option<OsString>) -> Result<Self, Error> {
        let status = Command::new(JAVAC)
            .arg("-version")
            .output()
            .map_err(|source| Error::Spawn {
                program: JAVAC.to_owned(),
                source,
            })?
            .status;

        if !status.success() {
            return Err(Error::CommandFailed {
                program: JAVAC.to_owned(),
                status,
            });
        }

        let scratch = tempfile::tempdir().map_err(|source| Error::io(env::temp_dir(), source))?;

        Ok(Self { classpath, scratch })
    }

    pub fn begin(&self, profile: &str) -> Result<PathBuf, Error> {
        let dir = self.scratch.path().join(profile);

        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|source| Error::io(&dir, source))?;
        }

        fs::create_dir_all(&dir).map_err(|source| Error::io(&dir, source))?;
        Ok(dir)
    }

    pub fn stage(work: &Path, path: &Path, formatted: &str) -> io::Result<Option<Staged>> {
        if path.file_name().is_some_and(|name| name == MODULE_INFO) {
            return Ok(None);
        }

        let source = fs::read_to_string(path)?;
        let root = source_root(path, &source);
        let copy_root = work.join("src").join(root_id(&root));
        let relative = path
            .strip_prefix(&root)
            .ok()
            .or_else(|| path.file_name().map(Path::new))
            .unwrap_or(path)
            .to_path_buf();

        let copy = copy_root.join(&relative);

        if let Some(parent) = copy.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::write(&copy, formatted)?;

        let class_stem = relative
            .with_extension("")
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join("/");

        Ok(Some(Staged {
            path: path.to_path_buf(),
            copy,
            root,
            copy_root,
            relative,
            class_stem,
        }))
    }

    pub fn compare(
        &self,
        work: &Path,
        staged: &[Staged],
        preserves_class_files: bool,
    ) -> Vec<(PathBuf, Verdict, PathBuf)> {
        let mut by_root: BTreeMap<&Path, Vec<&Staged>> = BTreeMap::new();

        for file in staged {
            by_root.entry(&file.root).or_default().push(file);
        }

        by_root
            .into_par_iter()
            .flat_map_iter(|(root, group)| {
                let out = work.join("out").join(root_id(root));

                self.compare_root(&out, root, group, preserves_class_files)
            })
            .collect()
    }

    fn compare_root(
        &self,
        out: &Path,
        root: &Path,
        group: Vec<&Staged>,
        preserves_class_files: bool,
    ) -> Vec<(PathBuf, Verdict, PathBuf)> {
        self.root_verdicts(out, root, group, preserves_class_files)
            .into_iter()
            .map(|(file, verdict)| (file.path.clone(), verdict, file.copy.clone()))
            .collect()
    }

    fn root_verdicts<'s>(
        &self,
        out: &Path,
        root: &Path,
        group: Vec<&'s Staged>,
        preserves_class_files: bool,
    ) -> Vec<(&'s Staged, Verdict)> {
        let shadow = out.join("shadow");

        if mirror(root, &shadow).is_err() {
            return group
                .into_iter()
                .map(|file| (file, Verdict::Skipped))
                .collect();
        }

        let mut verdicts = Vec::new();
        let before = out.join("before");
        let after = out.join("after");
        let copy_root = group[0].copy_root.clone();
        let original = Side::Original(&shadow);
        let formatted_path = [copy_root.as_path(), shadow.as_path()];

        let (compiled, skipped) = self.compile_all(group, original, &[&shadow], &before);

        for file in &skipped {
            let _ = fs::remove_file(&file.copy);
        }

        verdicts.extend(skipped.iter().map(|file| (*file, Verdict::Skipped)));

        let (compiled, broken) =
            self.compile_all(compiled, Side::Formatted, &formatted_path, &after);

        verdicts.extend(broken.iter().map(|file| (*file, Verdict::DoesNotCompile)));

        let compiled = if broken.is_empty() {
            compiled
        } else {
            let (again, lost) = self.compile_all(compiled, original, &[&shadow], &before);

            verdicts.extend(lost.iter().map(|file| (*file, Verdict::Skipped)));
            again
        };

        if !preserves_class_files {
            verdicts.extend(compiled.iter().map(|file| (*file, Verdict::Compiles)));
            return verdicts;
        }

        let differing = differing_classes(&before, &after);
        let blamed = blame(&compiled, &differing);

        verdicts.extend(compiled.iter().map(|file| {
            let verdict = if blamed.contains(&file.path) {
                Verdict::ClassFilesDiffer
            } else {
                Verdict::Identical
            };
            (*file, verdict)
        }));
        verdicts
    }

    fn compile_all<'a>(
        &self,
        files: Vec<&'a Staged>,
        side: Side<'_>,
        source_path: &[&Path],
        out: &Path,
    ) -> (Vec<&'a Staged>, Vec<&'a Staged>) {
        let mut remaining = files;
        let mut failed = Vec::new();

        for _ in 0..MAX_ROUNDS {
            if remaining.is_empty() {
                return (remaining, failed);
            }

            let inputs: Vec<PathBuf> = remaining.iter().map(|file| side.input(file)).collect();
            let Err(failure) = self.run(&inputs, source_path, out) else {
                return (remaining, failed);
            };
            let pruned = match side {
                Side::Original(shadow) => failure
                    .files
                    .iter()
                    .filter(|file| file.starts_with(shadow))
                    .filter(|file| fs::remove_file(file).is_ok())
                    .count(),
                Side::Formatted => 0,
            };
            let (bad, good): (Vec<&Staged>, Vec<&Staged>) = remaining
                .into_iter()
                .partition(|file| failure.files.contains(&side.input(file)));

            if bad.is_empty() && pruned == 0 {
                eprintln!(
                    "javac failed without naming a file it was given; skipping {} files:\n{}",
                    good.len(),
                    failure.excerpt
                );
                failed.extend(good);
                return (Vec::new(), failed);
            }

            failed.extend(bad);
            remaining = good;
        }

        failed.extend(remaining);
        (Vec::new(), failed)
    }

    fn run(&self, inputs: &[PathBuf], source_path: &[&Path], out: &Path) -> Result<(), Failure> {
        let unusable = |excerpt: String| Failure {
            files: HashSet::new(),
            excerpt,
        };

        if out.exists() {
            fs::remove_dir_all(out).map_err(|error| unusable(error.to_string()))?;
        }

        fs::create_dir_all(out).map_err(|error| unusable(error.to_string()))?;

        let arguments = out.with_extension("args");
        let listed: String = inputs
            .iter()
            .flat_map(|input| ["\"".to_owned(), argfile_escape(input), "\"\n".to_owned()])
            .collect();

        fs::write(&arguments, listed).map_err(|error| unusable(error.to_string()))?;

        let source_path =
            env::join_paths(source_path).map_err(|error| unusable(error.to_string()))?;
        let mut command = Command::new(JAVAC);

        command
            .args(JAVAC_FLAGS)
            .arg("-sourcepath")
            .arg(source_path)
            .arg("-d")
            .arg(out);

        if let Some(classpath) = &self.classpath {
            command.arg("-classpath").arg(classpath);
        }

        let mut argfile = OsString::from("@");

        argfile.push(&arguments);
        command.arg(argfile);

        let output = command
            .output()
            .map_err(|error| unusable(error.to_string()))?;

        if output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&output.stderr);

        Err(Failure {
            files: stderr
                .lines()
                .filter_map(|line| line.split_once(ERROR_MARKER))
                .filter_map(|(location, _)| location.rsplit_once(':'))
                .map(|(path, _)| PathBuf::from(path))
                .collect(),
            excerpt: stderr
                .lines()
                .take(EXCERPT_LINES)
                .collect::<Vec<_>>()
                .join("\n"),
        })
    }
}

struct Failure {
    files: HashSet<PathBuf>,
    excerpt: String,
}

fn mirror(root: &Path, shadow: &Path) -> io::Result<()> {
    if shadow.exists() {
        fs::remove_dir_all(shadow)?;
    }

    for entry in WalkDir::new(root).into_iter().filter_map(Result::ok) {
        let path = entry.path();

        if !entry.file_type().is_file() || path.extension().is_none_or(|ext| ext != "java") {
            continue;
        }

        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let target = shadow.join(relative);

        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }

        fs::copy(path, target)?;
    }
    Ok(())
}

fn root_id(root: &Path) -> String {
    let mut hasher = DefaultHasher::new();

    root.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn argfile_escape(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

fn class_files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let relative = entry.path().strip_prefix(dir).ok()?;
            let name = relative
                .components()
                .filter_map(|component| component.as_os_str().to_str())
                .collect::<Vec<_>>()
                .join("/");
            let bytes = fs::read(entry.path()).ok()?;
            Some((name, bytes))
        })
        .collect()
}

fn differing_classes(before: &Path, after: &Path) -> BTreeSet<String> {
    let before = class_files(before);
    let after = class_files(after);

    before
        .keys()
        .chain(after.keys())
        .filter(|name| before.get(*name) != after.get(*name))
        .cloned()
        .collect()
}

fn blame(compiled: &[&Staged], differing: &BTreeSet<String>) -> HashSet<PathBuf> {
    let mut blamed = HashSet::new();

    for class in differing {
        let stem = class.trim_end_matches(".class");
        let top_level = stem.split('$').next().unwrap_or(stem);
        let owner = compiled.iter().find(|file| file.class_stem == top_level);

        match owner {
            Some(file) => {
                blamed.insert(file.path.clone());
            }

            None => blamed.extend(compiled.iter().map(|file| file.path.clone())),
        }
    }
    blamed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::tempdir().expect("a temporary directory");

        for (path, text) in files {
            let path = dir.path().join(path);

            fs::create_dir_all(path.parent().expect("files have parents")).expect("writable");
            fs::write(path, text).expect("writable");
        }
        dir
    }

    #[test]
    #[ignore = "needs javac on PATH; run with --run-ignored"]
    fn each_file_gets_its_own_verdict_from_one_batch() {
        let sources = tree(&[
            (
                "src/p/Same.java",
                "package p;\nclass Same { int x = Other.Y; }\n",
            ),
            (
                "src/p/Changed.java",
                "package p;\nclass Changed { int x = 1; }\n",
            ),
            (
                "src/p/Broken.java",
                "package p;\nclass Broken { int x = 1; }\n",
            ),
            (
                "src/p/Invalid.java",
                "package p;\nclass Invalid { int x = missing; }\n",
            ),
            (
                "src/p/Other.java",
                "package p;\nclass Other { static final int Y = 2; }\n",
            ),
        ]);
        let javac = Javac::new(None).expect("javac runs");
        let work = javac.begin("test").expect("scratch");

        let staged: Vec<Staged> = [
            (
                "Same",
                "package p;\n\nclass Same {\n    int x = Other.Y;\n}\n",
            ),
            ("Changed", "package p;\nclass Changed { int x = 2; }\n"),
            ("Broken", "package p;\nclass Broken { int x = ; }\n"),
            (
                "Invalid",
                "package p;\nclass Invalid { int x = missing; }\n",
            ),
        ]
        .iter()
        .map(|(name, formatted)| {
            let path = sources.path().join(format!("src/p/{name}.java"));
            Javac::stage(&work, &path, formatted)
                .expect("staged")
                .expect("not a module")
        })
        .collect();

        let verdicts: BTreeMap<String, Verdict> = javac
            .compare(&work, &staged, true)
            .into_iter()
            .map(|(path, verdict, _)| {
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default();
                (name.to_owned(), verdict)
            })
            .collect();

        assert_eq!(verdicts["Same"], Verdict::Identical);
        assert_eq!(verdicts["Changed"], Verdict::ClassFilesDiffer);
        assert_eq!(verdicts["Broken"], Verdict::DoesNotCompile);
        assert_eq!(verdicts["Invalid"], Verdict::Skipped);
    }
}
