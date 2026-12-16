use std::{
    collections::{BTreeMap, HashMap},
    env,
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;
use zip::ZipArchive;

use super::{
    classfile::{self, ClassInfo},
    read_member,
};
use crate::java::packages::{Access, Members};

const JAVA_HOME: &str = "JAVA_HOME";
const JAVA_LANG: &str = "java.lang";
const RELEASE_FILE: &str = "release";
const VERSION_KEY: &str = "JAVA_VERSION=";
const CT_SYM: [&str; 2] = ["lib", "ct.sym"];
const SIGNATURE: &str = ".sig";
const LEGACY_FEATURE_PREFIX: &str = "1";
const MAX_RELEASE_BYTES: u64 = 64 * 1024;
const INFO_FILES: [&str; 2] = ["module-info", "package-info"];

#[derive(Debug)]
enum ClassSource {
    Entry(String),
    Bytes(Vec<u8>),
}

#[derive(Debug, Default)]
pub struct Jdk {
    packages: HashMap<String, Arc<Members>>,
    classes: HashMap<String, ClassSource>,
    archive: Mutex<Option<ZipArchive<BufReader<File>>>>,
}

impl Jdk {
    #[must_use]
    pub fn locate() -> Option<Self> {
        Self::from_home(&home()?)
    }

    #[must_use]
    pub fn from_home(home: &Path) -> Option<Self> {
        let letter = release_letter(feature_version(home)?)?;
        let archive = ZipArchive::new(BufReader::new(
            File::open(
                CT_SYM
                    .iter()
                    .fold(home.to_path_buf(), |path, part| path.join(part)),
            )
            .ok()?,
        ))
        .ok()?;
        let mut packages: BTreeMap<String, Members> = BTreeMap::new();
        let mut classes = HashMap::new();

        for name in archive.file_names().filter_map(Result::ok) {
            let Some((package, class)) = signature_class(&name, letter) else {
                continue;
            };

            if !class.contains('$') {
                packages
                    .entry(package.replace('/', "."))
                    .or_default()
                    .insert(class.to_owned(), Access::Public);
            }

            classes.insert(
                binary_name(package, class),
                ClassSource::Entry(name.to_string()),
            );
        }

        let jdk = Self {
            classes,
            archive: Mutex::new(Some(archive)),
            ..Self::from_packages(packages)
        };

        jdk.packages.contains_key(JAVA_LANG).then_some(jdk)
    }

    #[must_use]
    pub fn from_packages(packages: impl IntoIterator<Item = (String, Members)>) -> Self {
        Self {
            packages: packages
                .into_iter()
                .map(|(package, members)| (package, Arc::new(members)))
                .collect(),
            classes: HashMap::new(),
            archive: Mutex::new(None),
        }
    }

    #[must_use]
    pub fn with_classes(mut self, classes: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
        self.classes.extend(
            classes
                .into_iter()
                .map(|(binary, bytes)| (binary, ClassSource::Bytes(bytes))),
        );
        self
    }

    #[must_use]
    pub fn members(&self, package: &str) -> Option<Arc<Members>> {
        self.packages.get(package).cloned()
    }

    #[must_use]
    pub fn class_info(&self, binary: &str) -> Option<ClassInfo> {
        match self.classes.get(binary)? {
            ClassSource::Bytes(bytes) => classfile::class_info(bytes),

            ClassSource::Entry(entry) => {
                let bytes = read_member(self.archive.lock().as_mut()?, entry)?;

                classfile::class_info(&bytes)
            }
        }
    }
}

fn binary_name(package: &str, class: &str) -> String {
    if package.is_empty() {
        class.to_owned()
    } else {
        format!("{package}/{class}")
    }
}

fn home() -> Option<PathBuf> {
    if let Some(home) = env::var_os(JAVA_HOME).filter(|home| !home.is_empty()) {
        return Some(PathBuf::from(home));
    }

    let launcher = if cfg!(windows) { "java.exe" } else { "java" };

    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(launcher))
        .find(|path| path.is_file())
        .and_then(|path| fs::canonicalize(path).ok())
        .and_then(|path| Some(path.parent()?.parent()?.to_path_buf()))
}

fn feature_version(home: &Path) -> Option<u32> {
    let path = home.join(RELEASE_FILE);

    if fs::metadata(&path).ok()?.len() > MAX_RELEASE_BYTES {
        return None;
    }

    let text = fs::read_to_string(path).ok()?;
    let value = text
        .lines()
        .find_map(|line| line.trim().strip_prefix(VERSION_KEY))?
        .trim()
        .trim_matches('"');
    let mut parts = value.split(['.', '_', '-', '+']);

    let first = parts.next()?;
    let feature = if first == LEGACY_FEATURE_PREFIX {
        parts.next()?
    } else {
        first
    };

    feature.parse().ok()
}

fn release_letter(feature: u32) -> Option<char> {
    char::from_digit(feature, 36).map(|letter| letter.to_ascii_uppercase())
}

fn signature_class(entry: &str, letter: char) -> Option<(&str, &str)> {
    let (releases, rest) = entry.split_once('/')?;

    if !releases
        .chars()
        .all(|release| release.is_ascii_digit() || release.is_ascii_uppercase())
        || !releases.contains(letter)
    {
        return None;
    }

    let (_, path) = rest.split_once('/')?;
    let (directory, file) = path.rsplit_once('/')?;
    let class = file.strip_suffix(SIGNATURE)?;

    if class.is_empty() || INFO_FILES.contains(&class) {
        return None;
    }
    Some((directory, class))
}

#[cfg(test)]
pub mod tests {
    use std::io::Write;

    use zip::{ZipWriter, write::SimpleFileOptions};

    use super::*;
    use crate::dependencies::classfile::tests::{TypeShape, type_file};

    pub fn fake_home(root: &Path, version: &str, entries: &[&str]) -> PathBuf {
        let empty: Vec<(&str, Vec<u8>)> =
            entries.iter().map(|entry| (*entry, Vec::new())).collect();

        fake_home_with(root, version, &empty)
    }

    pub fn fake_home_with(root: &Path, version: &str, entries: &[(&str, Vec<u8>)]) -> PathBuf {
        let home = root.join("jdk");
        let lib = home.join("lib");

        fs::create_dir_all(&lib).unwrap();
        fs::write(
            home.join(RELEASE_FILE),
            format!("IMPLEMENTOR=\"test\"\nJAVA_VERSION=\"{version}\"\n"),
        )
        .unwrap();

        let mut writer = ZipWriter::new(File::create(lib.join("ct.sym")).unwrap());

        for (entry, bytes) in entries {
            writer
                .start_file(*entry, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }

        writer.finish().unwrap();
        home
    }

    #[test]
    fn the_current_release_comes_from_ct_sym() {
        let root = tempfile::tempdir().unwrap();
        let home = fake_home(
            root.path(),
            "21.0.2",
            &[
                "9ABCDEFGHIJKL/java.base/java/lang/String.sig",
                "L/java.base/java/lang/Object.sig",
                "89A/java.base/java/lang/Compiler.sig",
                "KL/java.base/java/util/SequencedMap.sig",
                "L/java.base/java/util/Map$Entry.sig",
                "L/java.base/module-info.sig",
                "L/java.base/java/lang/package-info.sig",
                "M/java.base/java/util/Newer.sig",
            ],
        );

        let jdk = Jdk::from_home(&home).unwrap();
        let names = |package: &str| {
            jdk.members(package)
                .map(|members| members.keys().cloned().collect::<Vec<_>>())
        };

        assert_eq!(
            names("java.lang"),
            Some(vec!["Object".to_owned(), "String".to_owned()])
        );
        assert_eq!(names("java.util"), Some(vec!["SequencedMap".to_owned()]));
        assert_eq!(names("java.io"), None);
    }

    #[test]
    fn classes_are_read_from_the_current_release_signatures() {
        let root = tempfile::tempdir().unwrap();
        let map = |nested: &[(&str, &str, &str, u16)]| {
            type_file(
                "java/util/Map",
                &TypeShape {
                    access: 0x0601,
                    super_class: Some("java/lang/Object"),
                    interfaces: &[],
                    nested,
                },
            )
        };

        let home = fake_home_with(
            root.path(),
            "21",
            &[
                ("L/java.base/java/lang/Object.sig", Vec::new()),
                (
                    "L/java.base/java/util/Map.sig",
                    map(&[("java/util/Map$Entry", "java/util/Map", "Entry", 0x0609)]),
                ),
                ("K/java.base/java/util/Map.sig", map(&[])),
                ("L/java.base/java/util/Map$Entry.sig", Vec::new()),
            ],
        );

        let jdk = Jdk::from_home(&home).unwrap();
        let info = jdk.class_info("java/util/Map").unwrap();

        assert_eq!(info.members().count(), 1);
        assert_eq!(jdk.class_info("java/lang/Object"), None);
        assert_eq!(jdk.class_info("java/util/Missing"), None);
        assert_eq!(
            jdk.members("java.util")
                .map(|members| members.keys().cloned().collect::<Vec<_>>()),
            Some(vec!["Map".to_owned()])
        );
    }

    #[test]
    fn versions_map_to_ct_sym_letters() {
        assert_eq!(release_letter(8), Some('8'));
        assert_eq!(release_letter(10), Some('A'));
        assert_eq!(release_letter(27), Some('R'));
        assert_eq!(release_letter(36), None);
    }

    #[test]
    fn a_home_without_java_lang_is_not_a_jdk() {
        let root = tempfile::tempdir().unwrap();
        let legacy = fake_home(
            root.path(),
            "1.8.0_392",
            &["8/java.base/java/util/List.sig"],
        );

        assert!(Jdk::from_home(&legacy).is_none());
        assert!(Jdk::from_home(&root.path().join("nowhere")).is_none());
    }
}
