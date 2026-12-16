use std::{
    fs,
    path::{Path, PathBuf},
};

use java_formatter::{
    FileKind, Style,
    config::{ConfigFile, Resolved},
};
use walkdir::WalkDir;

const STYLE_SUFFIX: &str = ".style.toml";

pub fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

pub fn sidecar(fixture: &Path) -> PathBuf {
    let mut name = fixture.as_os_str().to_owned();

    name.push(STYLE_SUFFIX);
    PathBuf::from(name)
}

pub fn style_for(fixture: &Path) -> Style {
    let path = sidecar(fixture);
    let mut resolved = Resolved::defaults();

    if let Ok(text) = fs::read_to_string(&path) {
        let config = ConfigFile::parse(&path, &text)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));

        for layer in config.layers_for(fixture) {
            resolved.apply(layer);
        }
    }
    Style::from_values(&resolved.values)
}

pub fn fixtures(suite: &str) -> Vec<PathBuf> {
    WalkDir::new(tests_dir().join("fixtures").join(suite))
        .sort_by_file_name()
        .into_iter()
        .map(|entry| entry.expect("the fixture tree is readable"))
        .filter(|entry| entry.file_type().is_file())
        .map(walkdir::DirEntry::into_path)
        .filter(|path| {
            let is_sidecar = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(STYLE_SUFFIX));
            !is_sidecar && FileKind::detect(path).is_some()
        })
        .collect()
}
