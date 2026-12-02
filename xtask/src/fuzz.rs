use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use walkdir::WalkDir;

use crate::{error::Error, run_command};

const SEEDS: [(&str, &str, &[&str]); 5] = [
    ("java_lossless", "tests/fixtures/java", &["java"]),
    ("java_format", "tests/fixtures/java", &["java"]),
    (
        "gradle_format",
        "tests/fixtures/gradle",
        &["gradle", "kts", "properties", "toml"],
    ),
    ("pom_format", "tests/fixtures/maven", &["xml"]),
    ("config_parse", "tests/fixtures", &["toml"]),
];

pub fn run(root: &Path, seconds: u64, only: Option<&str>) -> Result<(), Error> {
    let targets = targets(root)?;
    let selected: Vec<&String> = targets
        .iter()
        .filter(|target| only.is_none_or(|name| name == target.as_str()))
        .collect();

    if let Some(name) = only
        && selected.is_empty()
    {
        return Err(Error::UnknownFuzzTarget(name.to_owned()));
    }

    for target in selected {
        let corpus = root.join("fuzz/corpus").join(target);

        seed(root, target, &corpus)?;
        run_command(
            Command::new("cargo")
                .current_dir(root)
                .args(["+nightly", "fuzz", "run", "--sanitizer", "none", target])
                .arg(&corpus)
                .arg("--")
                .arg(format!("-max_total_time={seconds}"))
                .arg("-rss_limit_mb=4096")
                .arg("-timeout=10"),
        )?;
    }
    Ok(())
}

fn targets(root: &Path) -> Result<Vec<String>, Error> {
    let dir = root.join("fuzz/fuzz_targets");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map_err(|source| Error::io(&dir, source))?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()? == "rs").then(|| path.file_stem()?.to_str().map(str::to_owned))?
        })
        .collect();

    names.sort();
    Ok(names)
}

fn seed(root: &Path, target: &str, corpus: &Path) -> Result<(), Error> {
    fs::create_dir_all(corpus).map_err(|source| Error::io(corpus, source))?;

    let Some((_, dir, extensions)) = SEEDS.iter().find(|(name, _, _)| *name == target) else {
        return Ok(());
    };
    let source_dir: PathBuf = root.join(dir);

    if !source_dir.is_dir() {
        return Ok(());
    }
    for entry in WalkDir::new(&source_dir) {
        let entry = entry?;
        let matches = entry
            .path()
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| extensions.contains(&ext));

        if !entry.file_type().is_file() || !matches {
            continue;
        }

        let relative = entry
            .path()
            .strip_prefix(&source_dir)
            .unwrap_or(entry.path());
        let name = format!("seed-{}", relative.to_string_lossy().replace('/', "__"));
        let destination = corpus.join(name);

        fs::copy(entry.path(), &destination).map_err(|source| Error::io(&destination, source))?;
    }
    Ok(())
}
