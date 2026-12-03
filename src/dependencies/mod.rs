mod classfile;
mod gradle;
mod maven;
mod repository;
mod version;

use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use parking_lot::Mutex;
use rayon::prelude::*;
use zip::ZipArchive;

use self::maven::Resolver;
pub use self::repository::Repositories;

const MAX_CLASS_BYTES: u64 = 1024 * 1024;
const POM: &str = "pom.xml";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Elements(Arc<[String]>),
    Conflicting,
}

#[derive(Debug, Default)]
pub struct Library {
    jars: Vec<PathBuf>,
    entries: OnceLock<HashMap<String, Vec<usize>>>,
    cache: Mutex<HashMap<String, Option<Found>>>,
}

impl Library {
    #[must_use]
    pub fn from_jars(jars: Vec<PathBuf>) -> Self {
        Self {
            jars,
            entries: OnceLock::new(),
            cache: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn for_project(dir: &Path, repositories: &Repositories) -> Self {
        let mut resolver = Resolver::new(repositories);
        let mut jars = Vec::new();

        if dir.join(POM).is_file() {
            jars.extend(maven::project_jars(&mut resolver, &dir.join(POM)));
        }
        if gradle::is_project(dir) {
            let declared = gradle::dependencies(dir);
            let mut managed = BTreeMap::new();

            for bom in &declared {
                let Some(version) = bom.version.as_deref().filter(|v| version::is_exact(v)) else {
                    continue;
                };
                if let Some(model) = resolver.remote_model(&bom.group, &bom.artifact, version)
                    && model.packaging == "pom"
                {
                    for (key, entry) in &model.managed {
                        managed.entry(key.clone()).or_insert_with(|| entry.clone());
                    }
                }
            }
            jars.extend(maven::closure(&mut resolver, &declared, &managed));
        }

        let mut seen = std::collections::HashSet::new();

        jars.retain(|jar| seen.insert(jar.clone()));
        Self::from_jars(jars)
    }

    #[must_use]
    pub fn jars(&self) -> &[PathBuf] {
        &self.jars
    }

    fn entries(&self) -> &HashMap<String, Vec<usize>> {
        self.entries.get_or_init(|| {
            let listed: Vec<(usize, Vec<String>)> = self
                .jars
                .par_iter()
                .enumerate()
                .filter_map(|(index, jar)| {
                    let archive = ZipArchive::new(BufReader::new(File::open(jar).ok()?)).ok()?;
                    let names = archive
                        .file_names()
                        .filter_map(Result::ok)
                        .filter(|name| name.ends_with(".class"))
                        .map(std::borrow::Cow::into_owned)
                        .collect();

                    Some((index, names))
                })
                .collect();
            let mut entries: HashMap<String, Vec<usize>> = HashMap::new();

            for (index, names) in listed {
                for name in names {
                    entries.entry(name).or_default().push(index);
                }
            }
            entries
        })
    }

    fn read(&self, jar: usize, entry: &str) -> Option<Vec<u8>> {
        let file = File::open(self.jars.get(jar)?).ok()?;
        let mut archive = ZipArchive::new(BufReader::new(file)).ok()?;

        let member = archive.by_name(entry).ok()?;

        if member.size() > MAX_CLASS_BYTES {
            return None;
        }

        let mut bytes = Vec::new();

        member.take(MAX_CLASS_BYTES).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    #[must_use]
    pub fn lookup(&self, qualified: &str) -> Option<Found> {
        if let Some(cached) = self.cache.lock().get(qualified) {
            return cached.clone();
        }

        let found = self.find(qualified);

        self.cache
            .lock()
            .insert(qualified.to_owned(), found.clone());
        found
    }

    fn find(&self, qualified: &str) -> Option<Found> {
        let segments: Vec<&str> = qualified.split('.').collect();
        let entries = self.entries();

        (1..segments.len()).rev().find_map(|split| {
            let entry = format!(
                "{}/{}.class",
                segments[..split].join("/"),
                segments[split..].join("$")
            );
            let jars = entries.get(&entry)?;

            let mut orders: Vec<Vec<String>> = jars
                .iter()
                .filter_map(|jar| classfile::annotation_elements(&self.read(*jar, &entry)?))
                .collect();

            orders.dedup();
            match orders.len() {
                0 => None,
                1 => Some(Found::Elements(orders.remove(0).into())),
                _ => Some(Found::Conflicting),
            }
        })
    }
}

pub fn project_dir(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join(POM).is_file() || gradle::is_project(dir))
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use std::{fs, io::Write};

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    fn jar(path: &Path, classes: &[(&str, Vec<u8>)]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();

        let mut writer = ZipWriter::new(File::create(path).unwrap());

        for (name, bytes) in classes {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn annotations_resolve_from_jars_including_nested_types() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("a.jar");
        let second = root.path().join("b.jar");

        jar(
            &first,
            &[
                (
                    "lib/Column.class",
                    classfile::tests::annotation("lib/Column", &["name", "length"]),
                ),
                (
                    "lib/Outer$Inner.class",
                    classfile::tests::annotation("lib/Outer$Inner", &["b", "a"]),
                ),
                (
                    "lib/Plain.class",
                    classfile::tests::class_file("lib/Plain", 0x0021, &[]),
                ),
                (
                    "lib/Twice.class",
                    classfile::tests::annotation("lib/Twice", &["x", "y"]),
                ),
            ],
        );
        jar(
            &second,
            &[(
                "lib/Twice.class",
                classfile::tests::annotation("lib/Twice", &["y", "x"]),
            )],
        );

        let library = Library::from_jars(vec![first, second]);
        let elements = |names: &[&str]| {
            Some(Found::Elements(
                names.iter().map(|name| (*name).to_owned()).collect(),
            ))
        };

        assert_eq!(library.lookup("lib.Column"), elements(&["name", "length"]));
        assert_eq!(library.lookup("lib.Outer.Inner"), elements(&["b", "a"]));
        assert_eq!(library.lookup("lib.Plain"), None);
        assert_eq!(library.lookup("lib.Missing"), None);
        assert_eq!(library.lookup("lib.Twice"), Some(Found::Conflicting));
    }

    #[test]
    fn a_maven_project_reads_its_dependency_jars() {
        let root = tempfile::tempdir().unwrap();
        let m2 = root.path().join("m2");
        let project = root.path().join("app");
        let jar_path = maven::tests::publish(
            &m2,
            "org.lib",
            "lib",
            "1.0",
            "<project><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1.0</version></project>",
        );

        jar(
            &jar_path,
            &[(
                "org/lib/Column.class",
                classfile::tests::annotation("org/lib/Column", &["name", "length"]),
            )],
        );
        fs::create_dir_all(project.join("src/main/java/app")).unwrap();
        fs::write(
            project.join("pom.xml"),
            "<project><groupId>app</groupId><artifactId>app</artifactId><version>1</version><dependencies><dependency><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1.0</version></dependency></dependencies></project>",
        )
        .unwrap();

        let file = project.join("src/main/java/app/A.java");

        assert_eq!(project_dir(&file).as_deref(), Some(project.as_path()));

        let library = Library::for_project(&project, &Repositories::new(Some(m2), None));

        assert_eq!(library.jars(), [jar_path]);
        assert!(matches!(
            library.lookup("org.lib.Column"),
            Some(Found::Elements(_))
        ));
    }

    #[test]
    fn a_gradle_project_reads_jars_from_the_gradle_cache() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("files-2.1");
        let project = root.path().join("app");
        let jar_path = cache.join("org.lib/lib/2.0/abc123/lib-2.0.jar");

        jar(
            &jar_path,
            &[(
                "org/lib/Column.class",
                classfile::tests::annotation("org/lib/Column", &["name", "length"]),
            )],
        );
        fs::create_dir_all(&project).unwrap();
        fs::write(
            project.join("build.gradle.kts"),
            "dependencies { implementation(\"org.lib:lib\") }\n",
        )
        .unwrap();

        let library = Library::for_project(&project, &Repositories::new(None, Some(cache)));

        assert_eq!(library.jars(), [jar_path]);
    }
}
