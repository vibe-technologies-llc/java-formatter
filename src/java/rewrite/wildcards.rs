use std::collections::{BTreeMap, BTreeSet};

use crate::{
    config::WildcardImports,
    java::{
        index::{declared_types, package_name, type_name},
        lexer::{Lexed, TokenKind, TriviaKind},
        packages::{Access, MemberType, Packages},
        syntax::{Node, NodeKind, is_type_decl},
    },
};

const JAVA_LANG: &str = "java.lang";
const WILDCARD: &str = ".*";
const DOC_TAGS: [&str; 6] = [
    "@link",
    "@linkplain",
    "@see",
    "@throws",
    "@exception",
    "@value",
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Import {
    pub is_static: bool,
    pub is_module: bool,
    pub name: String,
}

impl Import {
    #[must_use]
    pub fn of(lexed: &Lexed<'_>, node: &Node) -> Self {
        let texts: Vec<&str> = node
            .tokens()
            .into_iter()
            .map(|token| lexed.text(token))
            .collect();
        let is_static = texts.get(1) == Some(&"static");
        let is_module = texts.get(1) == Some(&"module") && texts.len() > 3;

        let skip = (1 + usize::from(is_static || is_module)).min(texts.len());
        let end = texts.len().saturating_sub(1).max(skip);

        Self {
            is_static,
            is_module,
            name: texts[skip..end].concat(),
        }
    }

    fn single(name: String) -> Self {
        Self {
            is_static: false,
            is_module: false,
            name,
        }
    }

    fn is_type(&self) -> bool {
        !self.is_static && !self.is_module
    }

    fn on_demand(&self) -> Option<&str> {
        self.name.strip_suffix(WILDCARD)
    }

    fn simple(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }

    fn package(&self) -> Option<&str> {
        self.name.rsplit_once('.').map(|(package, _)| package)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    Declared,
    Type(String),
    Unbound,
    Ambiguous,
    Unknown,
}

#[derive(Debug, Default)]
struct Imports {
    singles: BTreeMap<String, BTreeSet<String>>,
    on_demand: BTreeSet<String>,
    static_singles: BTreeSet<String>,
    static_on_demand: BTreeSet<String>,
    modules: bool,
}

impl Imports {
    fn of<'a>(list: impl IntoIterator<Item = &'a Import>) -> Self {
        let mut imports = Self::default();

        for import in list {
            match (import.is_module, import.is_static, import.on_demand()) {
                (true, _, _) => imports.modules = true,

                (false, true, Some(owner)) => {
                    imports.static_on_demand.insert(owner.to_owned());
                }

                (false, true, None) => {
                    imports.static_singles.insert(import.simple().to_owned());
                }

                (false, false, Some(package)) => {
                    imports.on_demand.insert(package.to_owned());
                }

                (false, false, None) => {
                    imports
                        .singles
                        .entry(import.simple().to_owned())
                        .or_default()
                        .insert(import.name.clone());
                }
            }
        }
        imports
    }
}

pub struct Scope<'a> {
    packages: &'a Packages,
    package: String,
    declared: BTreeSet<String>,
    statics: bool,
}

impl<'a> Scope<'a> {
    #[must_use]
    pub fn new(lexed: &Lexed<'_>, tree: &Node, packages: &'a Packages) -> Self {
        Self {
            packages,
            package: package_name(lexed, tree).join("."),
            declared: tree
                .nodes()
                .filter(|node| is_type_decl(node.kind))
                .filter_map(|decl| type_name(lexed, decl))
                .collect(),
            statics: true,
        }
    }

    #[must_use]
    pub fn detached(packages: &'a Packages, package: &str, declared: &BTreeSet<String>) -> Self {
        Self {
            packages,
            package: package.to_owned(),
            declared: declared.clone(),
            statics: false,
        }
    }

    #[must_use]
    pub fn binding(&self, name: &str, imports: &[Import]) -> Binding {
        self.resolve(name, &Imports::of(imports))
    }

    fn qualify(package: &str, name: &str) -> String {
        if package.is_empty() {
            name.to_owned()
        } else {
            format!("{package}.{name}")
        }
    }

    fn resolve(&self, name: &str, imports: &Imports) -> Binding {
        if self.declared.contains(name) {
            return Binding::Declared;
        }

        if imports.static_singles.contains(name) {
            return Binding::Unknown;
        }

        if let Some(singles) = imports.singles.get(name) {
            return match singles.iter().next() {
                Some(only) if singles.len() == 1 => Binding::Type(only.clone()),
                _ => Binding::Ambiguous,
            };
        }

        let Some(own) = self.packages.members(&self.package) else {
            return Binding::Unknown;
        };

        match own.get(name) {
            Some(Access::Uncertain) => return Binding::Unknown,
            Some(_) => return Binding::Type(Self::qualify(&self.package, name)),
            None => {}
        }

        if imports.modules || (!self.statics && !imports.static_on_demand.is_empty()) {
            return Binding::Unknown;
        }

        let mut suppliers = BTreeSet::new();

        for owner in &imports.static_on_demand {
            let Some(types) = self.packages.type_members(owner) else {
                return Binding::Unknown;
            };

            match types.get(name) {
                Some(MemberType::Uncertain) => return Binding::Unknown,

                Some(member) => {
                    suppliers.extend(member.imported_into(&self.package).map(str::to_owned));
                }

                None => {}
            }
        }

        for package in imports
            .on_demand
            .iter()
            .map(String::as_str)
            .chain([JAVA_LANG])
            .filter(|package| *package != self.package)
        {
            let Some(members) = self.packages.members(package) else {
                return Binding::Unknown;
            };

            match members.get(name) {
                Some(Access::Public) => {
                    suppliers.insert(Self::qualify(package, name));
                }

                Some(Access::Uncertain) => return Binding::Unknown,
                Some(Access::Package) | None => {}
            }
        }

        let mut suppliers = suppliers.into_iter();

        match (suppliers.next(), suppliers.next()) {
            (None, _) => Binding::Unbound,
            (Some(only), None) => Binding::Type(only),
            (Some(_), Some(_)) => Binding::Ambiguous,
        }
    }

    pub fn check(
        &self,
        before: &[Import],
        after: &[Import],
        used: &BTreeSet<String>,
    ) -> Result<(), String> {
        let old: BTreeSet<&Import> = before.iter().collect();
        let new: BTreeSet<&Import> = after.iter().collect();
        let mut affected = BTreeSet::new();
        let mut added_singles = Vec::new();

        for import in new.difference(&old) {
            if !import.is_type() {
                return Err(import.name.clone());
            }
            if let Some(package) = import.on_demand() {
                let members = self
                    .packages
                    .members(package)
                    .ok_or_else(|| import.name.clone())?;

                affected.extend(members.keys().cloned());
            } else if used.contains(import.simple()) {
                affected.insert(import.simple().to_owned());
                added_singles.push(*import);
            } else {
                return Err(import.name.clone());
            }
        }

        for import in old.difference(&new) {
            match (import.is_type(), import.on_demand()) {
                (false, Some(_)) => return Err(import.name.clone()),

                (false, None) if import.is_module || used.contains(import.simple()) => {
                    return Err(import.name.clone());
                }

                (false, None) => {}

                (true, Some(package)) => {
                    let members = self
                        .packages
                        .members(package)
                        .ok_or_else(|| import.name.clone())?;

                    affected.extend(members.keys().cloned());
                }

                (true, None) => {
                    affected.insert(import.simple().to_owned());
                }
            }
        }

        let before = Imports::of(before);
        let after = Imports::of(after);

        for name in affected.iter().filter(|name| used.contains(*name)) {
            let was = self.resolve(name, &before);

            if matches!(was, Binding::Unknown | Binding::Ambiguous)
                || was != self.resolve(name, &after)
            {
                return Err(name.clone());
            }
        }

        for import in added_singles {
            if self.resolve(import.simple(), &after) != Binding::Type(import.name.clone()) {
                return Err(import.name.clone());
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Candidate {
    pub import: Import,
    pub commented: bool,
}

pub struct Request<'a> {
    pub mode: WildcardImports,
    pub threshold: usize,
    pub used: &'a BTreeSet<String>,
    pub declared_anywhere: &'a BTreeSet<String>,
}

#[must_use]
pub fn plan(
    scope: &Scope<'_>,
    candidates: &[Candidate],
    request: &Request<'_>,
) -> Vec<Vec<Import>> {
    let mut state: Vec<Vec<Import>> = candidates
        .iter()
        .map(|candidate| vec![candidate.import.clone()])
        .collect();

    match request.mode {
        WildcardImports::Preserve => {}
        WildcardImports::Expand => expand(scope, candidates, request, &mut state),
        WildcardImports::Collapse => collapse(scope, candidates, request, &mut state),
    }
    state
}

fn try_apply(
    scope: &Scope<'_>,
    state: &mut Vec<Vec<Import>>,
    used: &BTreeSet<String>,
    edit: impl FnOnce(&mut Vec<Vec<Import>>),
) {
    let mut next = state.clone();

    edit(&mut next);

    let before: Vec<Import> = state.iter().flatten().cloned().collect();
    let after: Vec<Import> = next.iter().flatten().cloned().collect();

    if scope.check(&before, &after, used).is_ok() {
        *state = next;
    }
}

fn expand(
    scope: &Scope<'_>,
    candidates: &[Candidate],
    request: &Request<'_>,
    state: &mut Vec<Vec<Import>>,
) {
    for (index, candidate) in candidates.iter().enumerate() {
        if candidate.commented || !candidate.import.is_type() {
            continue;
        }

        let Some(package) = candidate.import.on_demand() else {
            continue;
        };
        let Some(members) = scope.packages.members(package) else {
            continue;
        };
        let imports = Imports::of(state.iter().flatten());
        let implicit = package == JAVA_LANG || package == scope.package;
        let mut names = Vec::new();
        let mut unknown = false;

        for (name, access) in members.iter() {
            if implicit || *access != Access::Public || !request.used.contains(name) {
                continue;
            }

            let qualified = Scope::qualify(package, name);

            match scope.resolve(name, &imports) {
                Binding::Unknown => unknown = true,

                Binding::Type(bound)
                    if bound == qualified && !imports.singles.contains_key(name) =>
                {
                    names.push(Import::single(qualified));
                }

                _ => {}
            }
        }

        if unknown {
            continue;
        }

        try_apply(scope, state, request.used, |next| {
            next[index] = names;
        });
    }
}

fn collapse(
    scope: &Scope<'_>,
    candidates: &[Candidate],
    request: &Request<'_>,
    state: &mut Vec<Vec<Import>>,
) {
    let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut blocked = BTreeSet::new();

    for (index, candidate) in candidates.iter().enumerate() {
        let import = &candidate.import;

        if !import.is_type() || import.on_demand().is_some() {
            continue;
        }

        let Some(package) = import.package() else {
            continue;
        };

        if candidate.commented {
            blocked.insert(package);
            continue;
        }
        match groups.iter_mut().find(|(known, _)| *known == package) {
            Some((_, members)) => members.push(index),
            None => groups.push((package, vec![index])),
        }
    }

    for (package, indices) in groups {
        if blocked.contains(package) || package == JAVA_LANG || package == scope.package {
            continue;
        }

        let names: BTreeSet<&str> = indices
            .iter()
            .map(|index| candidates[*index].import.simple())
            .collect();

        if names.len() < request.threshold
            || !collapses_cleanly(scope, package, &names, state, request)
        {
            continue;
        }

        let wildcard = Import::single(format!("{package}{WILDCARD}"));
        let present = state.iter().flatten().any(|import| *import == wildcard);

        try_apply(scope, state, request.used, |next| {
            for (position, index) in indices.iter().enumerate() {
                next[*index] = if position == 0 && !present {
                    vec![wildcard.clone()]
                } else {
                    Vec::new()
                };
            }
        });
    }
}

fn collapses_cleanly(
    scope: &Scope<'_>,
    package: &str,
    names: &BTreeSet<&str>,
    state: &[Vec<Import>],
    request: &Request<'_>,
) -> bool {
    let Some(members) = scope.packages.members(package) else {
        return false;
    };

    if names
        .iter()
        .any(|name| members.get(*name) != Some(&Access::Public))
    {
        return false;
    }

    let imports = Imports::of(state.iter().flatten());
    let mut neighbours = Vec::new();

    for other in [scope.package.as_str(), JAVA_LANG].into_iter().chain(
        imports
            .on_demand
            .iter()
            .map(String::as_str)
            .filter(|other| *other != package),
    ) {
        match scope.packages.members(other) {
            Some(members) => neighbours.push(members),
            None => return false,
        }
    }

    members
        .keys()
        .filter(|name| request.used.contains(*name) && !names.contains(name.as_str()))
        .all(|name| {
            !request.declared_anywhere.contains(name)
                && neighbours.iter().all(|other| !other.contains_key(name))
        })
}

#[must_use]
pub fn used_names(lexed: &Lexed<'_>, tree: &Node) -> BTreeSet<String> {
    let excluded: BTreeSet<usize> = tree
        .children_of(NodeKind::ImportDecl)
        .flat_map(Node::tokens)
        .chain(
            tree.children_of(NodeKind::PackageDecl)
                .flat_map(Node::direct_tokens),
        )
        .collect();

    let mut used: BTreeSet<String> = (0..lexed.tokens.len())
        .filter(|index| lexed.kind(*index) == TokenKind::Ident && !excluded.contains(index))
        .map(|index| lexed.text(index).to_owned())
        .collect();

    for trivia in &lexed.trivia {
        let text = lexed.trivia_text(trivia);

        if trivia.kind == TriviaKind::BlockComment && text.starts_with("/**") {
            used.extend(tag_references(text));
        }

        if trivia.kind == TriviaKind::LineComment && text.starts_with("///") {
            used.extend(tag_references(text));
            used.extend(link_references(text));
        }
    }
    used
}

#[must_use]
pub fn declared_anywhere(lexed: &Lexed<'_>, tree: &Node) -> BTreeSet<String> {
    declared_types(lexed, tree, &[])
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn leading_identifier(text: &str) -> Option<String> {
    let end = text
        .find(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '$'))
        .unwrap_or(text.len());

    (end > 0).then(|| text[..end].to_owned())
}

fn tag_references(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();

    words
        .windows(2)
        .filter(|pair| DOC_TAGS.contains(&pair[0].trim_start_matches('{')))
        .filter_map(|pair| leading_identifier(pair[1]))
        .collect()
}

fn link_references(text: &str) -> Vec<String> {
    text.split('[')
        .skip(1)
        .filter_map(leading_identifier)
        .collect()
}

#[cfg(test)]
pub mod tests {
    use std::{path::Path, sync::Arc};

    use super::*;
    use crate::{
        Context, Style,
        dependencies::{Jdk, Library},
        java::{
            format_with,
            lexer::lex,
            packages::{Members, Reach, SourceTypes},
            parser::parse,
        },
    };

    pub fn members(names: &[&str]) -> Members {
        names
            .iter()
            .map(|name| ((*name).to_owned(), Access::Public))
            .collect()
    }

    pub fn packages(sources: &[&str]) -> Packages {
        let jdk = Jdk::from_packages([
            (
                "java.lang".to_owned(),
                members(&["Object", "Override", "String", "System"]),
            ),
            (
                "java.util".to_owned(),
                members(&[
                    "ArrayList",
                    "Date",
                    "HashMap",
                    "List",
                    "Map",
                    "Objects",
                    "Set",
                ]),
            ),
            ("java.awt".to_owned(), members(&["Color", "List", "Point"])),
            ("java.sql".to_owned(), members(&["Date", "Connection"])),
        ]);

        Packages::new(
            vec![(
                Arc::new(SourceTypes::from_sources(sources.iter().copied())),
                Reach::Visible,
            )],
            Some(Arc::new(Library::from_jars(Vec::new()))),
            Some(Arc::new(jdk)),
            false,
        )
    }

    fn rewrite(source: &str, mode: WildcardImports, threshold: usize, others: &[&str]) -> String {
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap();
        let mut sources = vec![source];

        sources.extend_from_slice(others);

        let packages = packages(&sources);
        let scope = Scope::new(&lexed, &tree, &packages);
        let candidates: Vec<Candidate> = tree
            .children_of(NodeKind::ImportDecl)
            .map(|node| Candidate {
                import: Import::of(&lexed, node),
                commented: false,
            })
            .collect();
        let used = used_names(&lexed, &tree);
        let declared = declared_anywhere(&lexed, &tree);

        let request = Request {
            mode,
            threshold,
            used: &used,
            declared_anywhere: &declared,
        };

        plan(&scope, &candidates, &request)
            .into_iter()
            .flatten()
            .map(|import| import.name)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_wildcard_expands_to_the_names_the_file_uses() {
        let source = "package app;\nimport java.util.*;\nclass A { List<String> a; Map<String, Set<Date>> b; /** {@link Objects} */ int c; }";

        assert_eq!(
            rewrite(source, WildcardImports::Expand, 5, &[]),
            "java.util.Date java.util.List java.util.Map java.util.Objects java.util.Set"
        );
    }

    #[test]
    fn names_two_wildcards_supply_leave_both_alone() {
        let source = "package app;\nimport java.util.*;\nimport java.awt.*;\nclass A { List a; Color c; Map m; }";

        assert_eq!(
            rewrite(source, WildcardImports::Expand, 5, &[]),
            "java.util.* java.awt.*"
        );
    }

    #[test]
    fn a_shadowing_name_is_not_imported_and_unknown_packages_stay() {
        let source =
            "package app;\nimport java.util.*;\nimport org.unknown.*;\nclass A { List a; }";
        let shadowed = "package app;\nimport java.util.*;\nclass A { List a; Date d; }";
        let own = "package app;\npublic class Date {}";

        assert_eq!(
            rewrite(source, WildcardImports::Expand, 5, &[]),
            "java.util.* org.unknown.*"
        );
        assert_eq!(
            rewrite(shadowed, WildcardImports::Expand, 5, &[own]),
            "java.util.List"
        );
    }

    const ASSERT: &str = "package org.junit;\npublic class Assert {\n    public static void assertEquals(long a, long b) {}\n}\n";
    const HOLDER: &str = "package lib;\npublic class Holder extends Base {\n    public static class Map {}\n    public class List {}\n}\n";
    const BASE: &str = "package lib;\npublic class Base {\n    public interface Set {}\n}\n";
    const ORPHAN: &str = "package lib;\npublic class Orphan extends gone.Missing {}\n";

    #[test]
    fn static_wildcards_supply_their_static_member_types_to_the_on_demand_tier() {
        let junit = "package app;\nimport java.util.*;\nimport static org.junit.Assert.*;\nclass A { List a; void t() { assertEquals(1, 1); } }";
        let inner = "package app;\nimport java.util.*;\nimport static lib.Holder.*;\nclass A { List a; Date d; }";
        let declared = "package app;\nimport java.util.*;\nimport static lib.Holder.*;\nclass A { List a; Map m; }";
        let inherited = "package app;\nimport java.util.*;\nimport static lib.Holder.*;\nclass A { List a; Set s; }";
        let library = [ASSERT, HOLDER, BASE];

        assert_eq!(
            rewrite(junit, WildcardImports::Expand, 5, &library),
            "java.util.List org.junit.Assert.*"
        );
        assert_eq!(
            rewrite(inner, WildcardImports::Expand, 5, &library),
            "java.util.Date java.util.List lib.Holder.*"
        );

        for source in [declared, inherited] {
            assert_eq!(
                rewrite(source, WildcardImports::Expand, 5, &library),
                "java.util.* lib.Holder.*",
                "{source}"
            );
        }
    }

    #[test]
    fn a_collapse_never_makes_a_static_member_type_ambiguous() {
        let source = "package app;\nimport java.util.List;\nimport java.util.Map;\nimport static lib.Holder.*;\nclass A { List a; Map m; }";
        let unrelated = "package app;\nimport java.util.List;\nimport java.util.Date;\nimport static lib.Holder.*;\nclass A { List a; Date d; }";
        let library = [HOLDER, BASE];

        assert_eq!(
            rewrite(source, WildcardImports::Collapse, 2, &library),
            "java.util.List java.util.Map lib.Holder.*"
        );
        assert_eq!(
            rewrite(unrelated, WildcardImports::Collapse, 2, &library),
            "java.util.* lib.Holder.*"
        );
    }

    #[test]
    fn unreadable_static_owners_and_module_imports_block_the_on_demand_tier() {
        let unknown = "package app;\nimport java.util.*;\nimport static org.unknown.Assert.*;\nclass A { List a; }";
        let orphan =
            "package app;\nimport java.util.*;\nimport static lib.Orphan.*;\nclass A { List a; }";
        let module =
            "package app;\nimport java.util.*;\nimport module java.base;\nclass A { List a; }";

        assert_eq!(
            rewrite(unknown, WildcardImports::Expand, 5, &[]),
            "java.util.* org.unknown.Assert.*"
        );
        assert_eq!(
            rewrite(orphan, WildcardImports::Expand, 5, &[ORPHAN]),
            "java.util.* lib.Orphan.*"
        );
        assert_eq!(
            rewrite(module, WildcardImports::Expand, 5, &[]),
            "java.util.* java.base"
        );
    }

    #[test]
    fn singles_collapse_past_the_threshold() {
        let source = "package app;\nimport java.util.List;\nimport java.util.Map;\nimport java.awt.Color;\nclass A { List a; Map b; Color c; }";

        assert_eq!(
            rewrite(source, WildcardImports::Collapse, 2, &[]),
            "java.util.* java.awt.Color"
        );
        assert_eq!(
            rewrite(source, WildcardImports::Collapse, 3, &[]),
            "java.util.List java.util.Map java.awt.Color"
        );
    }

    #[test]
    fn collapsing_never_brings_a_conflicting_name_into_scope() {
        let other_wildcard = "package app;\nimport java.util.List;\nimport java.util.Map;\nimport java.sql.*;\nclass A { List a; Map b; Date c; }";
        let same_package = "package app;\nimport java.util.List;\nimport java.util.Map;\nclass A { List a; Map b; Set c; }";
        let declared = "package app;\nimport java.util.List;\nimport java.util.Map;\nclass A { List a; Map b; class Objects {} }";
        let unbound = "package app;\nimport java.util.List;\nimport java.util.Map;\nclass A { List a; Map b; int Date; }";
        let own = "package app;\nclass Set {}";

        for (source, others) in [
            (other_wildcard, &[][..]),
            (same_package, &[own][..]),
            (declared, &[][..]),
            (unbound, &[][..]),
        ] {
            assert_eq!(
                rewrite(source, WildcardImports::Collapse, 2, others),
                rewrite(source, WildcardImports::Preserve, 2, others),
                "{source}"
            );
        }
    }

    #[test]
    fn the_check_rejects_a_changed_resolution() {
        let source = "package app;\nimport java.util.*;\nclass A { List a; }";
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap();
        let packages = packages(&[source]);

        let scope = Scope::new(&lexed, &tree, &packages);
        let used = used_names(&lexed, &tree);
        let wildcard = vec![Import::single("java.util.*".to_owned())];

        let check = |after: &[&str]| {
            let after: Vec<Import> = after
                .iter()
                .map(|name| Import::single((*name).to_owned()))
                .collect();

            scope.check(&wildcard, &after, &used)
        };

        assert_eq!(check(&["java.util.List"]), Ok(()));
        assert_eq!(check(&["java.awt.List"]), Err("List".to_owned()));
        assert_eq!(check(&["java.awt.*"]), Err("List".to_owned()));
        assert_eq!(check(&[]), Err("List".to_owned()));
        assert_eq!(
            check(&["java.util.List", "java.util.Map"]),
            Err("java.util.Map".to_owned())
        );
    }

    fn format(source: &str, settings: &[(&str, &str)], others: &[&str]) -> String {
        let style = Style::with_settings("test", settings.iter().copied()).unwrap();
        let mut sources = vec![source];

        sources.extend_from_slice(others);

        let packages = packages(&sources);
        let context = Context {
            packages: Some(&packages),
            ..Context::default()
        };
        let once = format_with(source, &style, Path::new("A.java"), &context).unwrap();

        let twice = format_with(&once, &style, Path::new("A.java"), &context).unwrap();

        assert_eq!(twice, once, "not idempotent");
        once
    }

    #[test]
    fn expanded_imports_are_sorted_into_the_layout() {
        let source = "package app;\n\n// header\n\nimport java.util.*;\nimport java.awt.Color;\n\nclass A {\n\n    List<String> a;\n    Map<String, Color> b;\n}\n";

        assert_eq!(
            format(source, &[("java.wildcard-imports", "expand")], &[]),
            "package app;\n\n// header\n\nimport java.awt.Color;\nimport java.util.List;\nimport java.util.Map;\n\nclass A {\n\n    List<String> a;\n    Map<String, Color> b;\n}\n"
        );
    }

    #[test]
    fn unsorted_expansions_take_the_wildcards_place_and_its_blank_line() {
        let source = "package app;\n\nimport java.awt.Color;\n\nimport java.util.*;\nimport java.sql.Time;\n\nclass A {\n\n    List<Color> a;\n    Map<Time, Set<String>> b;\n}\n";

        assert_eq!(
            format(
                source,
                &[
                    ("java.wildcard-imports", "expand"),
                    ("java.sort-imports", "false")
                ],
                &[]
            ),
            source.replace(
                "import java.util.*;",
                "import java.util.List;\nimport java.util.Map;\nimport java.util.Set;"
            )
        );
    }

    #[test]
    fn collapsed_imports_keep_the_first_ones_place_and_comments_pin_them() {
        let source = "package app;\n\nimport java.awt.Color;\nimport java.util.List;\nimport java.util.Map;\n\nclass A {\n\n    List<Color> a;\n    Map<String, String> b;\n}\n";
        let settings = [
            ("java.wildcard-imports", "collapse"),
            ("java.wildcard-threshold", "2"),
            ("java.sort-imports", "false"),
        ];
        let commented = source.replace("Map;", "Map; // why");

        assert_eq!(
            format(source, &settings, &[]),
            "package app;\n\nimport java.awt.Color;\nimport java.util.*;\n\nclass A {\n\n    List<Color> a;\n    Map<String, String> b;\n}\n"
        );
        assert_eq!(format(&commented, &settings, &[]), commented);
    }

    #[test]
    fn commented_wildcards_and_in_place_imports_are_never_expanded() {
        let commented = "package app;\n\nimport java.util.*; // all of it\n\nclass A {\n\n    List<String> a;\n}\n";
        let scattered = "package app;\n\nimport java.util.*;\n\nclass A {\n\n    List<String> a;\n}\n\nimport java.awt.*;\n";

        for source in [commented, scattered] {
            assert_eq!(
                format(source, &[("java.wildcard-imports", "expand")], &[]),
                source
            );
        }
    }

    #[test]
    fn doc_references_count_as_uses() {
        let source = "/** See {@link Alpha#run}, @see Beta and {@linkplain Gamma text}. Delta. */\n/// Uses [Epsilon] and [text][Zeta#x].\nclass A {}";
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap();

        let used = used_names(&lexed, &tree);

        for name in ["Alpha", "Beta", "Gamma", "Epsilon", "Zeta", "A"] {
            assert!(used.contains(name), "{name}");
        }

        assert!(!used.contains("Delta"));
    }
}
