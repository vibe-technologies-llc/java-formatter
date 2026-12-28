use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    sync::Arc,
};

use super::{PUBLIC, Packages, Reach, has_modifier};
use crate::{
    dependencies::ClassInfo,
    java::{
        index::{member_types, type_name},
        lexer::Lexed,
        rewrite::wildcards::{Binding, Import, Scope},
        syntax::{Node, NodeKind, is_type_decl},
    },
};

const PROTECTED: &str = "protected";
const PRIVATE: &str = "private";
const STATIC: &str = "static";
const JAVA_ROOT: &str = "java";
const JAVA_PREFIX: &str = "java.";
const JAVA_LANG: &str = "java.lang";
const OBJECT: &str = "Object";
const ENUM: &str = "java.lang.Enum";
const RECORD: &str = "java.lang.Record";
const ANNOTATION: &str = "java.lang.annotation.Annotation";
const MAX_SUPERTYPE_DEPTH: usize = 256;

#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct TypeId {
    pub package: String,
    pub binary: String,
}

impl TypeId {
    fn from_binary(path: &str) -> Self {
        let (package, binary) = path.rsplit_once('/').unwrap_or(("", path));

        Self {
            package: package.replace('/', "."),
            binary: binary.to_owned(),
        }
    }

    fn path(&self) -> String {
        if self.package.is_empty() {
            self.binary.clone()
        } else {
            format!("{}/{}", self.package.replace('.', "/"), self.binary)
        }
    }

    fn member(&self, name: &str) -> Self {
        Self {
            package: self.package.clone(),
            binary: format!("{}${name}", self.binary),
        }
    }

    fn is_object(&self) -> bool {
        self.package == JAVA_LANG && self.binary == OBJECT
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Protected,
    Package,
    Private,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemberType {
    Known {
        id: TypeId,
        canonical: String,
        visibility: Visibility,
        is_static: bool,
    },
    Uncertain,
}

impl MemberType {
    #[must_use]
    pub fn imported_into(&self, package: &str) -> Option<&str> {
        match self {
            Self::Known {
                canonical,
                visibility: Visibility::Public,
                is_static: true,
                ..
            } => Some(canonical),
            Self::Known {
                id,
                canonical,
                visibility: Visibility::Protected | Visibility::Package,
                is_static: true,
            } if id.package == package => Some(canonical),
            Self::Known { .. } | Self::Uncertain => None,
        }
    }

    fn inherited_into(&self, package: &str) -> Option<Self> {
        match self {
            Self::Known {
                visibility: Visibility::Private,
                ..
            } => None,
            Self::Known {
                id,
                visibility: Visibility::Package,
                ..
            } if id.package != package => None,
            other => Some(other.clone()),
        }
    }
}

pub type MemberTypes = BTreeMap<String, MemberType>;

#[derive(Debug)]
pub(super) struct FileScope {
    pub(super) package: String,
    pub(super) declared: BTreeSet<String>,
    pub(super) imports: Vec<Import>,
}

#[derive(Debug)]
enum Supertype {
    Written(Vec<String>),
    Implicit(&'static str),
}

#[derive(Debug)]
struct DeclaredMember {
    name: String,
    visibility: Visibility,
    is_static: bool,
}

#[derive(Debug)]
pub(super) struct SourceType {
    canonical: String,
    members: Vec<DeclaredMember>,
    supertypes: Vec<Supertype>,
    enclosing: Vec<TypeId>,
    type_params: BTreeSet<String>,
    file: Arc<FileScope>,
}

struct TypeData {
    package: String,
    members: Vec<(String, MemberType)>,
    supertypes: Vec<TypeId>,
}

pub(super) fn declare(
    lexed: &Lexed<'_>,
    tree: &Node,
    file: &Arc<FileScope>,
) -> Vec<(TypeId, SourceType)> {
    let mut declared = Vec::new();
    let mut pending: Vec<(&Node, Vec<TypeId>, String, BTreeSet<String>)> = tree
        .nodes()
        .filter(|node| is_type_decl(node.kind))
        .map(|decl| (decl, Vec::new(), file.package.clone(), BTreeSet::new()))
        .collect();

    while let Some((decl, enclosing, prefix, mut type_params)) = pending.pop() {
        let Some(name) = type_name(lexed, decl) else {
            continue;
        };
        let id = enclosing.last().map_or_else(
            || TypeId {
                package: file.package.clone(),
                binary: name.clone(),
            },
            |outer| outer.member(&name),
        );
        let canonical = qualify(&prefix, &name);

        type_params.extend(declared_type_params(lexed, decl));

        let in_interface = matches!(
            decl.kind,
            NodeKind::InterfaceDecl | NodeKind::AnnotationDecl
        );
        let members = member_types(decl)
            .filter_map(|member| declared_member(lexed, member, in_interface))
            .collect();
        let mut inner = enclosing.clone();

        inner.push(id.clone());

        for member in member_types(decl) {
            pending.push((
                member,
                inner.clone(),
                canonical.clone(),
                type_params.clone(),
            ));
        }

        let source = SourceType {
            canonical,
            members,
            supertypes: supertypes(lexed, decl),
            enclosing,
            type_params,
            file: Arc::clone(file),
        };

        declared.push((id, source));
    }
    declared
}

fn qualify(package: &str, name: &str) -> String {
    if package.is_empty() {
        name.to_owned()
    } else {
        format!("{package}.{name}")
    }
}

fn is_reserved(package: &str) -> bool {
    package == JAVA_ROOT || package.starts_with(JAVA_PREFIX)
}

fn declared_type_params(lexed: &Lexed<'_>, decl: &Node) -> Vec<String> {
    decl.child(NodeKind::TypeParams)
        .into_iter()
        .flat_map(|params| params.children_of(NodeKind::TypeParam))
        .filter_map(|param| param.direct_tokens().next())
        .map(|token| lexed.text(token).to_owned())
        .collect()
}

fn declared_member(lexed: &Lexed<'_>, member: &Node, in_interface: bool) -> Option<DeclaredMember> {
    let visibility = if has_modifier(lexed, member, PRIVATE) {
        Visibility::Private
    } else if has_modifier(lexed, member, PUBLIC) || in_interface {
        Visibility::Public
    } else if has_modifier(lexed, member, PROTECTED) {
        Visibility::Protected
    } else {
        Visibility::Package
    };

    Some(DeclaredMember {
        name: type_name(lexed, member)?,
        visibility,
        is_static: in_interface
            || member.kind != NodeKind::ClassDecl
            || has_modifier(lexed, member, STATIC),
    })
}

fn supertypes(lexed: &Lexed<'_>, decl: &Node) -> Vec<Supertype> {
    let written = |clause: NodeKind| -> Vec<Supertype> {
        decl.children_of(clause)
            .flat_map(|clause| clause.children_of(NodeKind::Type))
            .map(|ty| {
                Supertype::Written(
                    ty.direct_tokens()
                        .map(|token| lexed.text(token))
                        .filter(|text| *text != ".")
                        .map(str::to_owned)
                        .collect(),
                )
            })
            .collect()
    };
    let implicit = match decl.kind {
        NodeKind::EnumDecl => Some(ENUM),
        NodeKind::RecordDecl => Some(RECORD),
        NodeKind::AnnotationDecl => Some(ANNOTATION),
        _ => None,
    };

    implicit
        .map(Supertype::Implicit)
        .into_iter()
        .chain(written(NodeKind::ExtendsClause))
        .chain(written(NodeKind::ImplementsClause))
        .collect()
}

fn class_data(info: &ClassInfo, id: &TypeId) -> Option<TypeData> {
    if info.name != id.path() {
        return None;
    }

    let canonical = info.canonical(&info.name);
    let interface = info.is_interface();
    let members = info
        .members()
        .map(|nested| {
            let member = if nested.is_synthetic() {
                MemberType::Uncertain
            } else {
                MemberType::Known {
                    id: TypeId::from_binary(&nested.binary),
                    canonical: format!("{canonical}.{}", nested.name),
                    visibility: if interface || nested.is_public() {
                        Visibility::Public
                    } else if nested.is_private() {
                        Visibility::Private
                    } else if nested.is_protected() {
                        Visibility::Protected
                    } else {
                        Visibility::Package
                    },
                    is_static: interface || nested.is_static(),
                }
            };

            (nested.name.clone(), member)
        })
        .collect();

    Some(TypeData {
        package: id.package.clone(),
        members,
        supertypes: info
            .super_class
            .iter()
            .chain(&info.interfaces)
            .map(|binary| TypeId::from_binary(binary))
            .collect(),
    })
}

impl Packages {
    #[must_use]
    pub fn type_members(&self, canonical: &str) -> Option<Arc<MemberTypes>> {
        let mut stack = Vec::new();

        let id = self.canonical_type(canonical, &mut stack)?;

        self.member_types(&id, &mut stack)
    }

    fn canonical_type(&self, canonical: &str, stack: &mut Vec<TypeId>) -> Option<TypeId> {
        let segments: Vec<&str> = canonical.split('.').collect();
        let mut top = None;

        for split in 1..segments.len() {
            let package = segments[..split].join(".");
            let members = if is_reserved(&package) || self.is_jdk_package(&package) {
                self.jdk.as_ref().and_then(|jdk| jdk.members(&package))
            } else if self.complete() {
                self.members(&package)
            } else {
                return None;
            };

            if members.is_some_and(|members| members.contains_key(segments[split])) {
                top = Some((package, split));
                break;
            }
        }

        let (package, split) = top?;

        let start = TypeId {
            package,
            binary: segments[split].to_owned(),
        };

        self.walk(start, &segments[split + 1..], stack)
    }

    fn member_types(&self, id: &TypeId, stack: &mut Vec<TypeId>) -> Option<Arc<MemberTypes>> {
        if id.is_object() {
            return Some(Arc::default());
        }

        if let Some(cached) = self.types.lock().get(id) {
            return cached.clone();
        }

        if stack.contains(id) || stack.len() >= MAX_SUPERTYPE_DEPTH {
            return None;
        }

        stack.push(id.clone());

        let listed = self.list_member_types(id, stack).map(Arc::new);

        stack.pop();
        self.types.lock().insert(id.clone(), listed.clone());
        listed
    }

    fn list_member_types(&self, id: &TypeId, stack: &mut Vec<TypeId>) -> Option<MemberTypes> {
        let data = self.type_data(id, stack)?;
        let mut listed = MemberTypes::new();

        for (name, member) in data.members {
            match listed.entry(name) {
                Entry::Vacant(slot) => {
                    slot.insert(member);
                }

                Entry::Occupied(mut slot) => {
                    slot.insert(MemberType::Uncertain);
                }
            }
        }

        let declared: BTreeSet<String> = listed.keys().cloned().collect();

        for supertype in &data.supertypes {
            let inherited = self.member_types(supertype, stack)?;

            for (name, member) in inherited.iter() {
                if declared.contains(name) {
                    continue;
                }

                let Some(member) = member.inherited_into(&data.package) else {
                    continue;
                };

                match listed.entry(name.clone()) {
                    Entry::Vacant(slot) => {
                        slot.insert(member);
                    }

                    Entry::Occupied(mut slot) => {
                        if *slot.get() != member {
                            slot.insert(MemberType::Uncertain);
                        }
                    }
                }
            }
        }
        Some(listed)
    }

    fn type_data(&self, id: &TypeId, stack: &mut Vec<TypeId>) -> Option<TypeData> {
        let path = id.path();

        if self.is_jdk_package(&id.package) {
            return class_data(&self.jdk.as_ref()?.class_info(&path)?, id);
        }

        let library = self.library.as_ref().filter(|_| self.complete())?;
        let mut declared = self
            .sources
            .iter()
            .filter_map(|(types, reach)| Some((types.types.get(id)?, *reach)));

        match (declared.next(), declared.next()) {
            (None, _) => class_data(&library.class_info(&path)?, id),

            (Some((Some(source), Reach::Visible)), None) if !library.has_class(&path) => {
                let source = Arc::clone(source);

                self.source_data(&source, id, stack)
            }

            (Some(_), _) => None,
        }
    }

    fn source_data(
        &self,
        source: &SourceType,
        id: &TypeId,
        stack: &mut Vec<TypeId>,
    ) -> Option<TypeData> {
        let mut supertypes = Vec::new();

        for supertype in &source.supertypes {
            supertypes.push(match supertype {
                Supertype::Implicit(canonical) => self.canonical_type(canonical, stack)?,
                Supertype::Written(segments) => self.written_type(source, segments, stack)?,
            });
        }

        Some(TypeData {
            package: id.package.clone(),
            members: source
                .members
                .iter()
                .map(|member| {
                    (
                        member.name.clone(),
                        MemberType::Known {
                            id: id.member(&member.name),
                            canonical: format!("{}.{}", source.canonical, member.name),
                            visibility: member.visibility,
                            is_static: member.is_static,
                        },
                    )
                })
                .collect(),
            supertypes,
        })
    }

    fn written_type(
        &self,
        source: &SourceType,
        segments: &[String],
        stack: &mut Vec<TypeId>,
    ) -> Option<TypeId> {
        let (first, rest) = segments.split_first()?;

        if source.type_params.contains(first)
            || source.members.iter().any(|member| member.name == *first)
        {
            return None;
        }

        for outer in source.enclosing.iter().rev() {
            match self.member_types(outer, stack)?.get(first) {
                Some(MemberType::Known { id, .. }) => return self.walk(id.clone(), rest, stack),
                Some(MemberType::Uncertain) => return None,
                None => {}
            }
        }

        let file = &source.file;
        let scope = Scope::detached(self, &file.package, &file.declared);

        let base = match scope.binding(first, &file.imports) {
            Binding::Declared => self.canonical_type(&qualify(&file.package, first), stack)?,
            Binding::Type(canonical) => self.canonical_type(&canonical, stack)?,

            Binding::Unbound if !rest.is_empty() => {
                return self.canonical_type(&segments.join("."), stack);
            }

            Binding::Unbound | Binding::Ambiguous | Binding::Unknown => return None,
        };

        self.walk(base, rest, stack)
    }

    fn walk<S: AsRef<str>>(
        &self,
        start: TypeId,
        names: &[S],
        stack: &mut Vec<TypeId>,
    ) -> Option<TypeId> {
        let mut current = start;

        for name in names {
            current = match self.member_types(&current, stack)?.get(name.as_ref())? {
                MemberType::Known { id, .. } => id.clone(),
                MemberType::Uncertain => return None,
            };
        }
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dependencies::{
            Jdk, Library,
            classfile::tests::{TypeShape, type_file},
            library::tests::jar,
        },
        java::packages::{Access, Members, SourceTypes},
    };

    const PUBLIC_CLASS: u16 = 0x0021;
    const PUBLIC_INTERFACE: u16 = 0x0601;
    const PUBLIC_STATIC: u16 = 0x0009;
    const PUBLIC_INNER: u16 = 0x0001;

    fn shape<'a>(
        access: u16,
        super_class: Option<&'a str>,
        nested: &'a [(&'a str, &'a str, &'a str, u16)],
    ) -> TypeShape<'a> {
        TypeShape {
            access,
            super_class,
            interfaces: &[],
            nested,
        }
    }

    fn jdk() -> Jdk {
        let public = |names: &[&str]| -> Members {
            names
                .iter()
                .map(|name| ((*name).to_owned(), Access::Public))
                .collect()
        };

        Jdk::from_packages([
            (
                "java.lang".to_owned(),
                public(&["Enum", "Object", "String"]),
            ),
            ("java.util".to_owned(), public(&["List", "Map"])),
        ])
        .with_classes([
            (
                "java/lang/Enum".to_owned(),
                type_file(
                    "java/lang/Enum",
                    &shape(
                        PUBLIC_CLASS,
                        Some("java/lang/Object"),
                        &[(
                            "java/lang/Enum$EnumDesc",
                            "java/lang/Enum",
                            "EnumDesc",
                            0x0019,
                        )],
                    ),
                ),
            ),
            (
                "java/util/Map".to_owned(),
                type_file(
                    "java/util/Map",
                    &shape(
                        PUBLIC_INTERFACE,
                        Some("java/lang/Object"),
                        &[("java/util/Map$Entry", "java/util/Map", "Entry", 0x0609)],
                    ),
                ),
            ),
        ])
    }

    fn universe(sources: &[&str], library: Library) -> Packages {
        Packages::new(
            vec![(
                Arc::new(SourceTypes::from_sources(sources.iter().copied())),
                Reach::Visible,
            )],
            Some(Arc::new(library)),
            Some(Arc::new(jdk())),
            false,
        )
    }

    fn imported(packages: &Packages, owner: &str, into: &str) -> Option<Vec<String>> {
        packages.type_members(owner).map(|types| {
            types
                .iter()
                .filter_map(|(name, member)| match member {
                    MemberType::Uncertain => Some(format!("{name}?")),
                    known @ MemberType::Known { .. } => known
                        .imported_into(into)
                        .map(|canonical| format!("{name}={canonical}")),
                })
                .collect()
        })
    }

    #[test]
    fn source_types_list_declared_and_inherited_member_types() {
        let base = "package lib;\nimport java.util.Map;\npublic class Base implements Map {\n    public static class Shared {}\n    public class Inner {}\n    static class Local {}\n    protected static class Guarded {}\n    private static class Secret {}\n    public static class Hidden {}\n    public enum Mode { A }\n}\n";
        let child = "package lib;\npublic class Child extends Base implements Mixin {\n    public interface Hidden {}\n    private static class Shared {}\n}\n";
        let mixin =
            "package lib;\ninterface Mixin {\n    class Extra {}\n    record Point(int x) {}\n}\n";

        let packages = universe(&[base, child, mixin], Library::from_jars(Vec::new()));

        assert_eq!(
            imported(&packages, "lib.Child", "app"),
            Some(
                [
                    "Entry=java.util.Map.Entry",
                    "Extra=lib.Mixin.Extra",
                    "Hidden=lib.Child.Hidden",
                    "Mode=lib.Base.Mode",
                    "Point=lib.Mixin.Point",
                ]
                .map(str::to_owned)
                .to_vec()
            )
        );
        assert_eq!(
            imported(&packages, "lib.Child", "lib").map(|names| names.len()),
            Some(7)
        );
        assert_eq!(
            imported(&packages, "lib.Base.Mode", "app"),
            Some(vec!["EnumDesc=java.lang.Enum.EnumDesc".to_owned()])
        );
        assert_eq!(
            imported(&packages, "java.util.Map", "app"),
            Some(vec!["Entry=java.util.Map.Entry".to_owned()])
        );
    }

    #[test]
    fn unreadable_cyclic_or_clashing_supertypes_are_not_listed() {
        let orphan = "package lib;\npublic class Orphan extends missing.Gone {}\n";
        let cycle = "package lib;\npublic class Loop extends Loop.Inner {\n    public static class Inner {}\n}\n";
        let clash = "package lib;\npublic class Both implements Left, Right {}\ninterface Left { class Clash {} }\ninterface Right { class Clash {} }\n";
        let statics =
            "package lib;\nimport static lib.Both.*;\npublic class Through extends Clash {}\n";
        let nested = "package lib;\npublic class Outer {\n    public static class Base { public static class Deep {} }\n    public static class Sub extends Base {}\n}\n";

        let packages = universe(
            &[orphan, cycle, clash, statics, nested],
            Library::from_jars(Vec::new()),
        );
        let incomplete = universe(&[nested], Library::from_jars(Vec::new()).incomplete());

        assert_eq!(imported(&packages, "lib.Orphan", "app"), None);
        assert_eq!(imported(&packages, "lib.Loop", "app"), None);
        assert_eq!(
            imported(&packages, "lib.Both", "app"),
            Some(vec!["Clash?".to_owned()])
        );
        assert_eq!(imported(&packages, "lib.Through", "app"), None);
        assert_eq!(
            imported(&packages, "lib.Outer.Sub", "app"),
            Some(vec!["Deep=lib.Outer.Base.Deep".to_owned()])
        );
        assert_eq!(imported(&packages, "lib.Missing", "app"), None);
        assert_eq!(imported(&incomplete, "lib.Outer.Sub", "app"), None);
        assert_eq!(
            imported(&incomplete, "java.util.Map", "app"),
            Some(vec!["Entry=java.util.Map.Entry".to_owned()])
        );
    }

    #[test]
    fn jar_types_read_member_types_from_inner_classes() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("lib.jar");

        jar(
            &path,
            &[
                (
                    "org/lib/Assert.class",
                    type_file(
                        "org/lib/Assert",
                        &shape(PUBLIC_CLASS, Some("java/lang/Object"), &[]),
                    ),
                ),
                (
                    "org/lib/Base.class",
                    type_file(
                        "org/lib/Base",
                        &shape(
                            PUBLIC_CLASS,
                            Some("java/lang/Object"),
                            &[("org/lib/Base$Deep", "org/lib/Base", "Deep", PUBLIC_STATIC)],
                        ),
                    ),
                ),
                (
                    "org/lib/Outer.class",
                    type_file(
                        "org/lib/Outer",
                        &shape(
                            PUBLIC_CLASS,
                            Some("org/lib/Base"),
                            &[
                                ("org/lib/Outer$Open", "org/lib/Outer", "Open", PUBLIC_STATIC),
                                (
                                    "org/lib/Outer$Inner",
                                    "org/lib/Outer",
                                    "Inner",
                                    PUBLIC_INNER,
                                ),
                                ("org/lib/Outer$Synth", "org/lib/Outer", "Synth", 0x1009),
                            ],
                        ),
                    ),
                ),
                (
                    "org/lib/Api.class",
                    type_file(
                        "org/lib/Api",
                        &shape(
                            PUBLIC_INTERFACE,
                            Some("java/lang/Object"),
                            &[("org/lib/Api$Kind", "org/lib/Api", "Kind", PUBLIC_INNER)],
                        ),
                    ),
                ),
                (
                    "org/lib/Broken.class",
                    type_file(
                        "org/lib/Broken",
                        &shape(PUBLIC_CLASS, Some("org/gone/Missing"), &[]),
                    ),
                ),
            ],
        );

        let packages = universe(&[], Library::from_jars(vec![path]));

        assert_eq!(
            imported(&packages, "org.lib.Assert", "app"),
            Some(Vec::new())
        );
        assert_eq!(
            imported(&packages, "org.lib.Outer", "app"),
            Some(
                [
                    "Deep=org.lib.Base.Deep",
                    "Open=org.lib.Outer.Open",
                    "Synth?"
                ]
                .map(str::to_owned)
                .to_vec()
            )
        );
        assert_eq!(
            imported(&packages, "org.lib.Api", "app"),
            Some(vec!["Kind=org.lib.Api.Kind".to_owned()])
        );
        assert_eq!(imported(&packages, "org.lib.Broken", "app"), None);
    }
}
