#[path = "../../tests/support/profiles.rs"]
mod profiles;

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
};

use java_formatter::{Context, FileKind, Indexes, Style, format_file_with};
use rayon::prelude::*;
use walkdir::WalkDir;

use crate::{
    error::Error,
    javac::{Javac, Staged, Verdict},
};

const STACK_SIZE: usize = 256 * 1024 * 1024;
const REJECTED_INPUT: [&str; 5] = [
    "java-syntax",
    "xml-syntax",
    "unbalanced-delimiter",
    "unterminated-literal",
    "toml-syntax",
];

#[derive(Clone, Debug)]
enum Outcome {
    Stable,
    Skipped,
    Rejected(&'static str),
    JavacSkipped,
    JavacIdentical,
    JavacCompiles,
    Failed {
        code: String,
        output: Option<String>,
    },
}

#[derive(Debug)]
struct Profile {
    name: &'static str,
    style: Style,
    baseline: Option<Style>,
}

#[derive(Debug)]
struct Checked {
    outcome: Outcome,
    changed: Option<String>,
    by_overrides: bool,
}

#[derive(Debug)]
struct Swept<'f> {
    path: &'f PathBuf,
    outcome: Outcome,
    changed: bool,
    by_overrides: bool,
}

pub fn run(
    dirs: &[PathBuf],
    profile: &str,
    overrides: &[(String, String)],
    out: &Path,
    javac: Option<&Javac>,
) -> Result<(), Error> {
    let overridden = || {
        overrides
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    };

    Style::with_settings("--set", overridden())
        .map_err(|source| Error::InvalidOverride(Box::new(source)))?;

    let selected: Vec<Profile> = profiles::PROFILES
        .iter()
        .filter(|(name, _)| profile == "all" || *name == profile)
        .map(|(name, settings)| {
            let invalid = |source| Error::InvalidProfile {
                profile: name,
                source: Box::new(source),
            };
            let style = Style::with_settings(name, settings.iter().copied().chain(overridden()))
                .map_err(invalid)?;
            let baseline = if overrides.is_empty() {
                None
            } else {
                Some(Style::with_settings(name, settings.iter().copied()).map_err(invalid)?)
            };

            Ok(Profile {
                name,
                style,
                baseline,
            })
        })
        .collect::<Result<_, Error>>()?;

    if selected.is_empty() {
        return Err(Error::UnknownProfile(profile.to_owned()));
    }

    let files = collect(dirs)?;

    eprintln!(
        "{} files, {} profiles{}",
        files.len(),
        selected.len(),
        describe(overrides)
    );

    let pool = rayon::ThreadPoolBuilder::new()
        .stack_size(STACK_SIZE)
        .build()?;
    let mut failures = 0;

    for profile in &selected {
        let name = profile.name;
        let swept = sweep(&pool, &files, profile, javac.map(|javac| (javac, name)))?;
        let changed = swept.iter().filter(|file| file.changed).count();
        let by_overrides = swept.iter().filter(|file| file.by_overrides).count();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();

        for file in &swept {
            let label = match &file.outcome {
                Outcome::Stable => "stable".to_owned(),
                Outcome::Skipped => "skipped".to_owned(),
                Outcome::Rejected(code) => format!("rejected:{code}"),
                Outcome::JavacSkipped => "javac-skipped".to_owned(),
                Outcome::JavacIdentical => "javac-identical".to_owned(),
                Outcome::JavacCompiles => "javac-compiles".to_owned(),

                Outcome::Failed { code, output } => {
                    failures += 1;
                    save(out, name, code, file.path, output.as_deref())?;
                    eprintln!("{name}: {code}: {}", file.path.display());
                    code.clone()
                }
            };

            *counts.entry(label).or_default() += 1;
        }

        let by_overrides = if profile.baseline.is_some() {
            format!(", {by_overrides} changed by --set")
        } else {
            String::new()
        };

        eprintln!(
            "{name}: {} files, {changed} changed{by_overrides}, {counts:?}",
            swept.len()
        );
    }

    if failures == 0 {
        Ok(())
    } else {
        Err(Error::CorpusFailures(failures))
    }
}

fn describe(overrides: &[(String, String)]) -> String {
    overrides
        .iter()
        .map(|(key, value)| [" --set ", key, "=", value].concat())
        .collect()
}

fn collect(dirs: &[PathBuf]) -> Result<Vec<(PathBuf, FileKind)>, Error> {
    let mut files = Vec::new();

    for dir in dirs {
        for entry in WalkDir::new(dir) {
            let entry = entry?;

            if !entry.file_type().is_file() {
                continue;
            }

            if let Some(kind) = FileKind::detect(entry.path()) {
                files.push((entry.into_path(), kind));
            }
        }
    }

    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files)
}

fn sweep<'f>(
    pool: &rayon::ThreadPool,
    files: &'f [(PathBuf, FileKind)],
    profile: &Profile,
    javac: Option<(&Javac, &str)>,
) -> Result<Vec<Swept<'f>>, Error> {
    let work = javac.map(|(javac, name)| javac.begin(name)).transpose()?;
    let paths: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
    let checked: Vec<(Swept, Option<Staged>)> = pool.install(|| {
        let indexes = Indexes::build(&paths, |_| Some(profile.style.clone()));

        files
            .par_iter()
            .map(|(path, kind)| {
                let context = indexes.context(path, false);
                let checked = check(path, *kind, profile, &context);
                let swept = |outcome| Swept {
                    path,
                    outcome,
                    changed: checked.changed.is_some(),
                    by_overrides: checked.by_overrides,
                };

                match (&checked.outcome, &checked.changed, &work) {
                    (Outcome::Stable, Some(formatted), Some(work)) if *kind == FileKind::Java => {
                        let (outcome, staged) = stage(work, path, formatted);
                        (swept(outcome), staged)
                    }

                    _ => (swept(checked.outcome.clone()), None),
                }
            })
            .collect()
    });
    let mut swept = Vec::with_capacity(checked.len());
    let mut staged = Vec::new();

    for (file, copy) in checked {
        swept.push(file);
        staged.extend(copy);
    }

    let (Some((javac, _)), Some(work)) = (javac, work) else {
        return Ok(swept);
    };
    let preserves = !profile.style.java.changes_class_files();

    let verdicts: HashMap<PathBuf, Outcome> = pool
        .install(|| javac.compare(&work, &staged, preserves))
        .into_iter()
        .map(|(path, verdict, copy)| (path, javac_outcome(verdict, &copy)))
        .collect();

    for file in &mut swept {
        if let Some(verdict) = verdicts.get(file.path) {
            file.outcome = verdict.clone();
        }
    }
    Ok(swept)
}

fn stage(work: &Path, path: &Path, formatted: &str) -> (Outcome, Option<Staged>) {
    match Javac::stage(work, path, formatted) {
        Ok(Some(staged)) => (Outcome::Stable, Some(staged)),
        Ok(None) => (Outcome::JavacSkipped, None),
        Err(_) => (
            Outcome::Failed {
                code: "javac-scratch".to_owned(),
                output: Some(formatted.to_owned()),
            },
            None,
        ),
    }
}

fn javac_outcome(verdict: Verdict, copy: &Path) -> Outcome {
    let failed = |code: &str| Outcome::Failed {
        code: code.to_owned(),
        output: fs::read_to_string(copy).ok(),
    };

    match verdict {
        Verdict::Skipped => Outcome::JavacSkipped,
        Verdict::Identical => Outcome::JavacIdentical,
        Verdict::Compiles => Outcome::JavacCompiles,
        Verdict::DoesNotCompile => failed("javac-output-does-not-compile"),
        Verdict::ClassFilesDiffer => failed("javac-class-files-differ"),
    }
}

fn check(path: &Path, kind: FileKind, profile: &Profile, context: &Context<'_>) -> Checked {
    let style = &profile.style;
    let failed = |outcome| Checked {
        outcome,
        changed: None,
        by_overrides: false,
    };

    let Ok(source) = fs::read_to_string(path) else {
        return failed(Outcome::Skipped);
    };
    let once = match format_file_with(kind, &source, style, path, context) {
        Ok(once) => once,

        Err(error) => {
            let code = error.code();
            let outcome = if REJECTED_INPUT.contains(&code) {
                Outcome::Rejected(code)
            } else {
                Outcome::Failed {
                    code: code.to_owned(),
                    output: None,
                }
            };

            return failed(outcome);
        }
    };
    match format_file_with(kind, &once, style, path, context) {
        Ok(twice) if twice == once => {
            let by_overrides = profile.baseline.as_ref().is_some_and(|baseline| {
                format_file_with(kind, &source, baseline, path, context)
                    .is_ok_and(|base| base != once)
            });

            Checked {
                outcome: Outcome::Stable,
                changed: (once != source).then_some(once),
                by_overrides,
            }
        }

        Ok(_) => failed(Outcome::Failed {
            code: "not-idempotent".to_owned(),
            output: Some(once),
        }),
        Err(error) => failed(Outcome::Failed {
            code: format!("second-pass-{}", error.code()),
            output: Some(once),
        }),
    }
}

fn save(
    out: &Path,
    profile: &str,
    code: &str,
    path: &Path,
    output: Option<&str>,
) -> Result<(), Error> {
    let dir = out.join(profile).join(code);

    fs::create_dir_all(&dir).map_err(|source| Error::io(&dir, source))?;

    let flat: String = path
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .filter(|part| *part != "/")
        .collect::<Vec<_>>()
        .join("__");
    let input = dir.join(&flat);

    fs::copy(path, &input).map_err(|source| Error::io(&input, source))?;

    if let Some(output) = output {
        let first = dir.join(format!("{flat}.formatted"));

        fs::write(&first, output).map_err(|source| Error::io(&first, source))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweeps_read_the_tree_through_the_runner_indexes() {
        let tree = tempfile::tempdir().expect("a temporary directory");
        let package = tree.path().join("p");

        fs::create_dir_all(&package).expect("writable");
        fs::write(
            package.join("Ann.java"),
            "package p;\n\n@interface Ann {\n    int b();\n\n    int a();\n}\n",
        )
        .expect("writable");
        fs::write(
            package.join("Use.java"),
            "package p;\n\n@Ann(a = 1, b = 2)\nclass Use {}\n",
        )
        .expect("writable");

        let profile = Profile {
            name: "test",
            style: Style::with_settings("test", [("java.sort-annotation-elements", "true")])
                .expect("a valid setting"),
            baseline: Some(Style::with_settings("test", []).expect("the defaults")),
        };
        let files = collect(&[tree.path().to_path_buf()]).expect("a readable tree");
        let pool = rayon::ThreadPoolBuilder::new()
            .build()
            .expect("a thread pool");

        let swept = sweep(&pool, &files, &profile, None).expect("a sweep");
        let by_overrides: Vec<&str> = swept
            .iter()
            .filter(|file| file.by_overrides)
            .filter_map(|file| file.path.file_name()?.to_str())
            .collect();

        assert_eq!(by_overrides, ["Use.java"]);
        assert!(
            swept
                .iter()
                .all(|file| matches!(file.outcome, Outcome::Stable))
        );
    }
}
