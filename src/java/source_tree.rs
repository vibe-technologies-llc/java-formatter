use std::{
    fs,
    path::{Path, PathBuf},
};

use ignore::WalkBuilder;
use rayon::prelude::*;

use super::{
    index::AnnotationIndex,
    packages::{Reach, SourceTypes},
};

const SOURCE_DIR: &str = "src";
const JAVA_DIR: &str = "java";
const MAIN_SET: &str = "main";
const FOREIGN_DIRS: [&str; 3] = ["kotlin", "groovy", "scala"];

fn java_files(root: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = WalkBuilder::new(root)
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .map(ignore::DirEntry::into_path)
        .filter(|path| path.extension().is_some_and(|ext| ext == "java"))
        .collect();

    paths.sort();
    paths
}

impl AnnotationIndex {
    #[must_use]
    pub fn build(root: &Path) -> Self {
        let parts: Vec<Self> = java_files(root)
            .par_iter()
            .filter_map(|path| fs::read_to_string(path).ok())
            .map(|source| Self::from_source(&source))
            .collect();
        let mut index = Self::default();

        for part in parts {
            index.merge(part);
        }
        index
    }
}

impl SourceTypes {
    #[must_use]
    pub fn scan(root: &Path) -> Self {
        let parts: Vec<Self> = java_files(root)
            .par_iter()
            .map(|path| {
                fs::read_to_string(path).map_or_else(
                    |_| Self::unreadable(),
                    |source| Self::from_sources([source.as_str()]),
                )
            })
            .collect();
        let mut types = Self::default();

        for part in parts {
            types.merge(part);
        }
        types
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SourceRoots {
    pub roots: Vec<(PathBuf, Reach)>,
    pub foreign: bool,
}

#[must_use]
pub fn related_roots(root: &Path) -> SourceRoots {
    let alone = || SourceRoots {
        roots: vec![(root.to_path_buf(), Reach::Visible)],
        foreign: false,
    };
    let name = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    };
    let set_dir = root.parent();
    let src = set_dir.and_then(Path::parent);

    let (Some(own_set), Some(src)) = (name(set_dir), src) else {
        return alone();
    };

    if name(Some(root)).as_deref() != Some(JAVA_DIR)
        || name(Some(src)).as_deref() != Some(SOURCE_DIR)
    {
        return alone();
    }

    let Ok(entries) = fs::read_dir(src) else {
        return alone();
    };
    let mut sets: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect();

    sets.sort();

    let mut roots = Vec::new();
    let mut foreign = false;

    for (set, dir) in sets {
        foreign |= FOREIGN_DIRS
            .iter()
            .any(|language| dir.join(language).is_dir());

        let java = dir.join(JAVA_DIR);

        if !java.is_dir() {
            continue;
        }

        let reach = if set == own_set || set == MAIN_SET {
            Reach::Visible
        } else {
            Reach::Hidden
        };

        roots.push((java, reach));
    }

    if !roots.iter().any(|(path, _)| path == root) {
        return alone();
    }
    SourceRoots { roots, foreign }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_source_sets_are_found_and_only_main_is_visible_from_tests() {
        let root = tempfile::tempdir().unwrap();
        let module = root.path();

        for dir in [
            "src/main/java",
            "src/test/java",
            "src/integration/java",
            "src/main/resources",
        ] {
            fs::create_dir_all(module.join(dir)).unwrap();
        }

        let roots = related_roots(&module.join("src/test/java"));

        assert_eq!(
            roots,
            SourceRoots {
                roots: vec![
                    (module.join("src/integration/java"), Reach::Hidden),
                    (module.join("src/main/java"), Reach::Visible),
                    (module.join("src/test/java"), Reach::Visible),
                ],
                foreign: false,
            }
        );

        fs::create_dir_all(module.join("src/main/kotlin")).unwrap();

        assert!(related_roots(&module.join("src/main/java")).foreign);
        assert_eq!(
            related_roots(module).roots,
            vec![(module.to_path_buf(), Reach::Visible)]
        );
    }
}
