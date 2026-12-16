pub(crate) mod classfile;
mod gradle;
mod jdk;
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
use zip::ZipArchive;

use self::maven::{Jars, Resolver};
pub use self::{
    classfile::{ClassInfo, Nested},
    jdk::Jdk,
    repository::Repositories,
};
use crate::java::packages::{Access, Members};

const MAX_CLASS_BYTES: u64 = 1024 * 1024;
const POM: &str = "pom.xml";
const CLASS_SUFFIX: &str = ".class";
const META_INF: &str = "META-INF";
const INFO_CLASSES: [&str; 2] = ["module-info", "package-info"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Elements(Arc<[String]>),
    Conflicting,
}

#[derive(Debug, Default)]
pub struct Library {
    jars: Vec<PathBuf>,
    complete: bool,
    entries: OnceLock<HashMap<String, Vec<usize>>>,
    packages: OnceLock<HashMap<String, Vec<String>>>,
    cache: Mutex<HashMap<String, Option<Found>>>,
    members: Mutex<HashMap<String, Arc<Members>>>,
}

impl Library {
    #[must_use]
    pub fn from_jars(jars: Vec<PathBuf>) -> Self {
        Self {
            jars,
            complete: true,
            entries: OnceLock::new(),
            packages: OnceLock::new(),
            cache: Mutex::new(HashMap::new()),
            members: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn incomplete(self) -> Self {
        Self {
            complete: false,
            ..self
        }
    }

    #[must_use]
    pub fn for_project(dir: &Path, repositories: &Repositories) -> Self {
        let mut resolver = Resolver::new(repositories);
        let mut jars = Vec::new();
        let mut complete = true;

        let mut take = |found: Jars| {
            jars.extend(found.paths);
            complete &= found.complete;
        };

        if dir.join(POM).is_file() {
            take(maven::project_jars(&mut resolver, &dir.join(POM)));
        }

        if gradle::is_project(dir) {
            let declared = gradle::dependencies(dir);
            let mut managed = BTreeMap::new();

            if declared.opaque {
                take(Jars {
                    paths: Vec::new(),
                    complete: false,
                });
            }

            for bom in &declared.dependencies {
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

            take(maven::closure(
                &mut resolver,
                &declared.dependencies,
                &managed,
            ));
        }

        let mut seen = std::collections::HashSet::new();

        jars.retain(|jar| seen.insert(jar.clone()));

        let library = Self::from_jars(jars);

        if complete {
            library
        } else {
            library.incomplete()
        }
    }

    #[must_use]
    pub fn jars(&self) -> &[PathBuf] {
        &self.jars
    }

    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.complete
    }

    #[must_use]
    pub fn package_members(&self, package: &str) -> Arc<Members> {
        if let Some(cached) = self.members.lock().get(package) {
            return Arc::clone(cached);
        }

        let members = Arc::new(self.list_package(package));

        self.members
            .lock()
            .insert(package.to_owned(), Arc::clone(&members));
        members
    }

    fn packages(&self) -> &HashMap<String, Vec<String>> {
        self.packages.get_or_init(|| {
            let mut packages: HashMap<String, Vec<String>> = HashMap::new();

            for entry in self.entries().keys() {
                if let Some((package, class)) = top_level_class(entry) {
                    packages.entry(package).or_default().push(class.to_owned());
                }
            }

            for classes in packages.values_mut() {
                classes.sort();
            }
            packages
        })
    }

    fn list_package(&self, package: &str) -> Members {
        let Some(classes) = self.packages().get(package) else {
            return Members::new();
        };
        let directory = package.replace('.', "/");
        let entry = |class: &str| {
            if directory.is_empty() {
                format!("{class}{CLASS_SUFFIX}")
            } else {
                format!("{directory}/{class}{CLASS_SUFFIX}")
            }
        };
        let mut by_jar: BTreeMap<usize, Vec<(&String, String)>> = BTreeMap::new();

        for class in classes {
            let name = entry(class);

            if let Some(&jar) = self.entries().get(&name).and_then(|jars| jars.first()) {
                by_jar.entry(jar).or_default().push((class, name));
            }
        }

        let mut members = Members::new();

        for (jar, wanted) in by_jar {
            let names: Vec<&str> = wanted.iter().map(|(_, name)| name.as_str()).collect();
            let read = self.read_all(jar, &names);

            for ((class, _), bytes) in wanted.iter().zip(read) {
                let access = match bytes.as_deref().and_then(classfile::is_public) {
                    Some(true) => Access::Public,
                    Some(false) => Access::Package,
                    None => Access::Uncertain,
                };

                members.insert((*class).clone(), access);
            }
        }
        members
    }

    fn read_all(&self, jar: usize, entries: &[&str]) -> Vec<Option<Vec<u8>>> {
        let archive = self
            .jars
            .get(jar)
            .and_then(|path| File::open(path).ok())
            .and_then(|file| ZipArchive::new(BufReader::new(file)).ok());
        let Some(mut archive) = archive else {
            return vec![None; entries.len()];
        };

        entries
            .iter()
            .map(|entry| read_member(&mut archive, entry))
            .collect()
    }

    fn entries(&self) -> &HashMap<String, Vec<usize>> {
        self.entries.get_or_init(|| {
            let listed: Vec<(usize, Vec<String>)> = self
                .jars
                .iter()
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

        read_member(&mut archive, entry)
    }

    #[must_use]
    pub fn class_info(&self, binary: &str) -> Option<ClassInfo> {
        let entry = format!("{binary}{CLASS_SUFFIX}");
        let jar = *self.entries().get(&entry)?.first()?;

        classfile::class_info(&self.read(jar, &entry)?)
    }

    #[must_use]
    pub fn has_class(&self, binary: &str) -> bool {
        self.entries()
            .contains_key(&format!("{binary}{CLASS_SUFFIX}"))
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

fn read_member(archive: &mut ZipArchive<BufReader<File>>, entry: &str) -> Option<Vec<u8>> {
    let member = archive.by_name(entry).ok()?;

    if member.size() > MAX_CLASS_BYTES {
        return None;
    }

    let mut bytes = Vec::new();

    member.take(MAX_CLASS_BYTES).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn top_level_class(entry: &str) -> Option<(String, &str)> {
    let path = entry.strip_suffix(CLASS_SUFFIX)?;
    let (directory, class) = path.rsplit_once('/').unwrap_or(("", path));

    if class.is_empty()
        || class.contains('$')
        || INFO_CLASSES.contains(&class)
        || directory.split('/').next() == Some(META_INF)
    {
        return None;
    }
    Some((directory.replace('/', "."), class))
}

pub fn project_dir(file: &Path) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join(POM).is_file() || gradle::is_project(dir))
        .map(Path::to_path_buf)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{fs, io::Write, sync::mpsc, thread, time::Duration};

    use rayon::prelude::*;
    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;

    pub fn jar(path: &Path, classes: &[(&str, Vec<u8>)]) {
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
    fn packages_list_their_top_level_classes_with_access() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("a.jar");
        let second = root.path().join("b.jar");

        jar(
            &first,
            &[
                (
                    "lib/Open.class",
                    classfile::tests::class_file("lib/Open", 0x0021, &[]),
                ),
                (
                    "lib/Hidden.class",
                    classfile::tests::class_file("lib/Hidden", 0x0020, &[]),
                ),
                (
                    "lib/Open$Inner.class",
                    classfile::tests::class_file("lib/Open$Inner", 0x0021, &[]),
                ),
                ("lib/Broken.class", b"nope".to_vec()),
                ("lib/package-info.class", Vec::new()),
                (
                    "META-INF/versions/9/lib/Open.class",
                    classfile::tests::class_file("lib/Open", 0x0021, &[]),
                ),
                (
                    "Root.class",
                    classfile::tests::class_file("Root", 0x0021, &[]),
                ),
            ],
        );
        jar(
            &second,
            &[(
                "lib/Hidden.class",
                classfile::tests::class_file("lib/Hidden", 0x0021, &[]),
            )],
        );

        let library = Library::from_jars(vec![first, second]);
        let members = library.package_members("lib");

        assert_eq!(
            members.iter().collect::<Vec<_>>(),
            vec![
                (&"Broken".to_owned(), &Access::Uncertain),
                (&"Hidden".to_owned(), &Access::Package),
                (&"Open".to_owned(), &Access::Public),
            ]
        );
        assert_eq!(library.package_members("").len(), 1);
        assert!(library.package_members("other").is_empty());
        assert!(library.is_complete());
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
        assert!(library.is_complete());
        assert!(matches!(
            library.lookup("org.lib.Column"),
            Some(Found::Elements(_))
        ));

        fs::write(
            project.join("pom.xml"),
            "<project><groupId>app</groupId><artifactId>app</artifactId><version>1</version><dependencies><dependency><groupId>org.gone</groupId><artifactId>gone</artifactId><version>1.0</version></dependency></dependencies></project>",
        )
        .unwrap();

        assert!(
            !Library::for_project(
                &project,
                &Repositories::new(Some(root.path().join("m2")), None)
            )
            .is_complete()
        );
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

    #[test]
    fn first_lookups_from_inside_a_rayon_pool_finish() {
        const JARS: usize = 64;
        const ROUNDS: usize = 200;
        const THREADS: usize = 16;
        const LOOKUPS: usize = 6;

        let root = tempfile::tempdir().unwrap();
        let jars: Vec<PathBuf> = (0..JARS)
            .map(|index| {
                let path = root.path().join(format!("{index}.jar"));
                let name = format!("lib/C{index}");

                jar(
                    &path,
                    &[(
                        &format!("{name}.class"),
                        classfile::tests::class_file(&name, 0x0021, &[]),
                    )],
                );
                path
            })
            .collect();
        let (done, finished) = mpsc::channel();

        thread::spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(THREADS)
                .build()
                .unwrap();

            let found = (0..ROUNDS).all(|_| {
                let library = Library::from_jars(jars.clone());

                pool.install(|| {
                    (0..LOOKUPS)
                        .into_par_iter()
                        .all(|index| library.lookup(&format!("lib.C{index}")).is_none())
                })
            });

            done.send(found).unwrap();
        });

        assert_eq!(finished.recv_timeout(Duration::from_secs(60)), Ok(true));
    }
}
