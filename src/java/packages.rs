mod types;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, btree_map::Entry},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use ignore::WalkBuilder;
use parking_lot::Mutex;
use rayon::prelude::*;

use self::types::{FileScope, SourceType, declare};
pub use self::types::{MemberType, MemberTypes, TypeId, Visibility};
use super::{
    index::{package_name, type_name},
    lexer::{Lexed, lex},
    parser::parse,
    rewrite::wildcards::Import,
    syntax::{Child, Node, NodeKind, is_type_decl},
};
use crate::dependencies::{Jdk, Library};

const SOURCE_DIR: &str = "src";
const JAVA_DIR: &str = "java";
const MAIN_SET: &str = "main";
const FOREIGN_DIRS: [&str; 3] = ["kotlin", "groovy", "scala"];
const PUBLIC: &str = "public";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Package,
    Public,
    Uncertain,
}

pub type Members = BTreeMap<String, Access>;

#[derive(Debug, Default)]
pub struct SourceTypes {
    packages: BTreeMap<String, Members>,
    types: BTreeMap<TypeId, Option<Arc<SourceType>>>,
    incomplete: bool,
}

impl SourceTypes {
    #[must_use]
    pub fn scan(root: &Path) -> Self {
        let mut paths: Vec<PathBuf> = WalkBuilder::new(root)
            .build()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
            .map(ignore::DirEntry::into_path)
            .filter(|path| path.extension().is_some_and(|ext| ext == "java"))
            .collect();

        paths.sort();

        let parts: Vec<Self> = paths
            .par_iter()
            .map(|path| {
                fs::read_to_string(path).map_or_else(
                    |_| Self {
                        incomplete: true,
                        ..Self::default()
                    },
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

    #[must_use]
    pub fn from_sources<'a>(sources: impl IntoIterator<Item = &'a str>) -> Self {
        let mut types = Self::default();

        for source in sources {
            types.add(source);
        }
        types
    }

    #[must_use]
    pub const fn is_complete(&self) -> bool {
        !self.incomplete
    }

    fn add(&mut self, source: &str) {
        let lexed = lex(source);
        let tree = if lexed.unterminated.is_some() {
            None
        } else {
            parse(&lexed).ok()
        };
        let Some(tree) = tree else {
            self.incomplete = true;
            return;
        };

        let package = package_name(&lexed, &tree).join(".");
        let members = self.packages.entry(package.clone()).or_default();
        let mut declared = BTreeSet::new();

        for decl in tree.nodes().filter(|node| is_type_decl(node.kind)) {
            let Some(name) = type_name(&lexed, decl) else {
                continue;
            };
            let access = if has_modifier(&lexed, decl, PUBLIC) {
                Access::Public
            } else {
                Access::Package
            };

            declared.insert(name.clone());
            merge_access(members, name, access);
        }

        let file = Arc::new(FileScope {
            package,
            declared,
            imports: tree
                .children_of(NodeKind::ImportDecl)
                .map(|node| Import::of(&lexed, node))
                .collect(),
        });

        for (id, source) in declare(&lexed, &tree, &file) {
            insert_type(&mut self.types, id, Some(Arc::new(source)));
        }
    }

    fn merge(&mut self, other: Self) {
        self.incomplete |= other.incomplete;

        for (package, members) in other.packages {
            let mine = self.packages.entry(package).or_default();

            for (name, access) in members {
                merge_access(mine, name, access);
            }
        }

        for (id, source) in other.types {
            insert_type(&mut self.types, id, source);
        }
    }
}

fn has_modifier(lexed: &Lexed<'_>, decl: &Node, modifier: &str) -> bool {
    decl.child(NodeKind::Modifiers).is_some_and(|modifiers| {
        modifiers
            .children
            .iter()
            .any(|child| matches!(child, Child::Token(token) if lexed.text(*token) == modifier))
    })
}

fn insert_type(
    types: &mut BTreeMap<TypeId, Option<Arc<SourceType>>>,
    id: TypeId,
    source: Option<Arc<SourceType>>,
) {
    match types.entry(id) {
        Entry::Vacant(slot) => {
            slot.insert(source);
        }

        Entry::Occupied(mut slot) => {
            slot.insert(None);
        }
    }
}

fn merge_access(members: &mut Members, name: String, access: Access) {
    let slot = members.entry(name).or_insert(access);

    *slot = (*slot).max(access);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Visible,
    Hidden,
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

#[derive(Debug, Default)]
pub struct Packages {
    sources: Vec<(Arc<SourceTypes>, Reach)>,
    library: Option<Arc<Library>>,
    jdk: Option<Arc<Jdk>>,
    foreign: bool,
    cache: Mutex<HashMap<String, Option<Arc<Members>>>>,
    types: Mutex<HashMap<TypeId, Option<Arc<MemberTypes>>>>,
}

impl Packages {
    #[must_use]
    pub fn new(
        sources: Vec<(Arc<SourceTypes>, Reach)>,
        library: Option<Arc<Library>>,
        jdk: Option<Arc<Jdk>>,
        foreign: bool,
    ) -> Self {
        Self {
            sources,
            library,
            jdk,
            foreign,
            cache: Mutex::new(HashMap::new()),
            types: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn members(&self, package: &str) -> Option<Arc<Members>> {
        if let Some(cached) = self.cache.lock().get(package) {
            return cached.clone();
        }

        let found = self.find(package);

        self.cache.lock().insert(package.to_owned(), found.clone());
        found
    }

    fn complete(&self) -> bool {
        self.library
            .as_ref()
            .is_some_and(|library| library.is_complete())
            && !self.foreign
            && self.sources.iter().all(|(types, _)| types.is_complete())
    }

    fn is_jdk_package(&self, package: &str) -> bool {
        self.jdk
            .as_ref()
            .is_some_and(|jdk| jdk.members(package).is_some())
    }

    fn find(&self, package: &str) -> Option<Arc<Members>> {
        if let Some(members) = self.jdk.as_ref().and_then(|jdk| jdk.members(package)) {
            return Some(members);
        }

        let library = self.library.as_ref().filter(|_| self.complete())?;
        let mut merged = Members::new();

        for (types, reach) in &self.sources {
            for (name, access) in types.packages.get(package).into_iter().flatten() {
                let access = match reach {
                    Reach::Visible => *access,
                    Reach::Hidden => Access::Uncertain,
                };

                merge_access(&mut merged, name.clone(), access);
            }
        }

        for (name, access) in library.package_members(package).iter() {
            merge_access(&mut merged, name.clone(), *access);
        }
        (!merged.is_empty()).then(|| Arc::new(merged))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(members: Option<Arc<Members>>) -> Option<Vec<(String, Access)>> {
        members.map(|members| {
            members
                .iter()
                .map(|(name, access)| (name.clone(), *access))
                .collect()
        })
    }

    #[test]
    fn top_level_types_are_indexed_with_their_access() {
        let types = SourceTypes::from_sources([
            "package a.b;\npublic class Open { class Nested {} }\nclass Hidden {}\n",
            "package a.b;\n@Deprecated public @interface Marker {}\nrecord Point(int x) {}\n",
            "class Default {}",
        ]);
        let packages = Packages::new(
            vec![(Arc::new(types), Reach::Visible)],
            Some(Arc::new(Library::from_jars(Vec::new()))),
            None,
            false,
        );

        assert_eq!(
            names(packages.members("a.b")),
            Some(vec![
                ("Hidden".to_owned(), Access::Package),
                ("Marker".to_owned(), Access::Public),
                ("Open".to_owned(), Access::Public),
                ("Point".to_owned(), Access::Package),
            ])
        );
        assert_eq!(
            names(packages.members("")),
            Some(vec![("Default".to_owned(), Access::Package)])
        );
        assert_eq!(packages.members("a"), None);
    }

    #[test]
    fn nothing_outside_the_jdk_is_known_without_a_complete_library() {
        let types = Arc::new(SourceTypes::from_sources(["package a; public class A {}"]));
        let broken = Arc::new(SourceTypes::from_sources(["package a; class {"]));
        let jdk = Arc::new(Jdk::from_packages([(
            "java.lang".to_owned(),
            Members::from([("String".to_owned(), Access::Public)]),
        )]));
        let library = || Some(Arc::new(Library::from_jars(Vec::new())));

        let without = Packages::new(
            vec![(Arc::clone(&types), Reach::Visible)],
            None,
            Some(Arc::clone(&jdk)),
            false,
        );
        let incomplete = Packages::new(
            vec![(Arc::clone(&types), Reach::Visible)],
            Some(Arc::new(Library::from_jars(Vec::new()).incomplete())),
            Some(Arc::clone(&jdk)),
            false,
        );
        let unparsable = Packages::new(
            vec![
                (Arc::clone(&types), Reach::Visible),
                (broken, Reach::Hidden),
            ],
            library(),
            Some(Arc::clone(&jdk)),
            false,
        );
        let foreign = Packages::new(
            vec![(Arc::clone(&types), Reach::Visible)],
            library(),
            Some(Arc::clone(&jdk)),
            true,
        );
        let hidden = Packages::new(vec![(types, Reach::Hidden)], library(), Some(jdk), false);

        for packages in [&without, &incomplete, &unparsable, &foreign] {
            assert!(packages.members("java.lang").is_some());
            assert_eq!(packages.members("a"), None);
        }

        assert_eq!(
            names(hidden.members("a")),
            Some(vec![("A".to_owned(), Access::Uncertain)])
        );
    }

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
