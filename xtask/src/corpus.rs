#[path = "../../tests/support/profiles.rs"]
mod profiles;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use java_formatter::{FileKind, Style, format_file};
use rayon::prelude::*;
use walkdir::WalkDir;

use crate::error::Error;

const STACK_SIZE: usize = 256 * 1024 * 1024;
const REJECTED_INPUT: [&str; 5] = [
    "java-syntax",
    "xml-syntax",
    "unbalanced-delimiter",
    "unterminated-literal",
    "toml-syntax",
];

#[derive(Debug)]
enum Outcome {
    Stable,
    Skipped,
    Rejected(&'static str),
    Failed {
        code: String,
        output: Option<String>,
    },
}

pub fn run(dirs: &[PathBuf], profile: &str, out: &Path) -> Result<(), Error> {
    let selected: Vec<(&'static str, Style)> = profiles::PROFILES
        .iter()
        .filter(|(name, _)| profile == "all" || *name == profile)
        .map(|(name, settings)| {
            Style::with_settings(name, settings.iter().copied())
                .map(|style| (*name, style))
                .map_err(|source| Error::InvalidProfile {
                    profile: name,
                    source: Box::new(source),
                })
        })
        .collect::<Result<_, _>>()?;

    if selected.is_empty() {
        return Err(Error::UnknownProfile(profile.to_owned()));
    }

    let files = collect(dirs)?;

    eprintln!("{} files, {} profiles", files.len(), selected.len());

    let pool = rayon::ThreadPoolBuilder::new()
        .stack_size(STACK_SIZE)
        .build()?;
    let mut failures = 0;

    for (name, style) in &selected {
        let outcomes: Vec<(&PathBuf, Outcome)> = pool.install(|| {
            files
                .par_iter()
                .map(|(path, kind)| (path, check(path, *kind, style)))
                .collect()
        });

        let mut counts: BTreeMap<String, usize> = BTreeMap::new();

        for (path, outcome) in &outcomes {
            let label = match outcome {
                Outcome::Stable => "stable".to_owned(),
                Outcome::Skipped => "skipped".to_owned(),
                Outcome::Rejected(code) => format!("rejected:{code}"),
                Outcome::Failed { code, output } => {
                    failures += 1;
                    save(out, name, code, path, output.as_deref())?;
                    eprintln!("{name}: {code}: {}", path.display());
                    code.clone()
                }
            };

            *counts.entry(label).or_default() += 1;
        }
        eprintln!("{name}: {counts:?}");
    }

    if failures == 0 {
        Ok(())
    } else {
        Err(Error::CorpusFailures(failures))
    }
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

fn check(path: &Path, kind: FileKind, style: &Style) -> Outcome {
    let Ok(source) = fs::read_to_string(path) else {
        return Outcome::Skipped;
    };
    let once = match format_file(kind, &source, style, path) {
        Ok(once) => once,
        Err(error) => {
            let code = error.code();

            return if REJECTED_INPUT.contains(&code) {
                Outcome::Rejected(code)
            } else {
                Outcome::Failed {
                    code: code.to_owned(),
                    output: None,
                }
            };
        }
    };
    match format_file(kind, &once, style, path) {
        Ok(twice) if twice == once => Outcome::Stable,
        Ok(_) => Outcome::Failed {
            code: "not-idempotent".to_owned(),
            output: Some(once),
        },
        Err(error) => Outcome::Failed {
            code: format!("second-pass-{}", error.code()),
            output: Some(once),
        },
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
