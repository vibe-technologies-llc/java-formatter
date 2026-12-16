use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use ignore::WalkBuilder;
use rayon::prelude::*;

use super::{
    lexer::{Lexed, lex},
    parser::parse,
    syntax::{Node, NodeKind, is_type_decl},
};

const TYPE_KEYWORDS: [&str; 4] = ["class", "interface", "enum", "record"];
const ANNOTATION_MARKER: &str = "@interface";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnnotationIndex {
    types: BTreeMap<String, Declared>,
}

impl Default for AnnotationIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Declared {
    Elements(Vec<String>),
    Conflicting,
}

impl AnnotationIndex {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            types: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn from_source(source: &str) -> Self {
        let mut index = Self::default();

        if source.contains(ANNOTATION_MARKER) {
            index.add_source(source);
        }
        index
    }

    pub fn add_source(&mut self, source: &str) {
        let lexed = lex(source);

        if lexed.unterminated.is_some() {
            return;
        }

        let Ok(tree) = parse(&lexed) else {
            return;
        };

        self.add_tree(&lexed, &tree);
    }

    pub fn add_tree(&mut self, lexed: &Lexed<'_>, tree: &Node) {
        let package = package_name(lexed, tree);

        for (name, elements) in annotation_types(lexed, tree, &package) {
            self.insert(name, elements);
        }
    }

    #[must_use]
    pub fn build(root: &Path) -> Self {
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
            .filter_map(|path| fs::read_to_string(path).ok())
            .map(|source| Self::from_source(&source))
            .collect();
        let mut index = Self::default();

        for part in parts {
            index.merge(part);
        }
        index
    }

    pub fn merge(&mut self, other: Self) {
        for (name, declared) in other.types {
            match declared {
                Declared::Elements(elements) => self.insert(name, elements),

                Declared::Conflicting => {
                    self.types.insert(name, Declared::Conflicting);
                }
            }
        }
    }

    #[must_use]
    pub fn elements(&self, qualified: &str) -> Option<&[String]> {
        match self.types.get(qualified)? {
            Declared::Elements(elements) => Some(elements),
            Declared::Conflicting => None,
        }
    }

    #[must_use]
    pub fn contains(&self, qualified: &str) -> bool {
        self.types.contains_key(qualified)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    fn insert(&mut self, name: String, elements: Vec<String>) {
        let declared = match self.types.get(&name) {
            None => Declared::Elements(elements),
            Some(Declared::Elements(existing)) if *existing == elements => return,
            Some(_) => Declared::Conflicting,
        };

        self.types.insert(name, declared);
    }
}

#[must_use]
pub fn source_root(path: &Path, source: &str) -> PathBuf {
    let directory = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let package = declared_package(source);
    let mut root = directory.clone();

    for segment in package.iter().rev() {
        if root.file_name().and_then(|name| name.to_str()) != Some(segment.as_str()) {
            return directory;
        }

        root.pop();
    }
    if root.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        root
    }
}

fn declared_package(source: &str) -> Vec<String> {
    let lexed = lex(source);

    if lexed.unterminated.is_some() {
        return Vec::new();
    }
    parse(&lexed).map_or_else(|_| Vec::new(), |tree| package_name(&lexed, &tree))
}

pub fn package_name(lexed: &Lexed<'_>, tree: &Node) -> Vec<String> {
    let Some(package) = tree.child(NodeKind::PackageDecl) else {
        return Vec::new();
    };

    package
        .direct_tokens()
        .map(|token| lexed.text(token))
        .filter(|text| !matches!(*text, "package" | "." | ";"))
        .map(str::to_owned)
        .collect()
}

pub fn type_name(lexed: &Lexed<'_>, decl: &Node) -> Option<String> {
    let mut tokens = decl.direct_tokens();

    tokens.find(|token| TYPE_KEYWORDS.contains(&lexed.text(*token)))?;
    tokens.next().map(|token| lexed.text(token).to_owned())
}

pub fn member_types(decl: &Node) -> impl Iterator<Item = &Node> {
    decl.nodes()
        .filter(|node| matches!(node.kind, NodeKind::ClassBody | NodeKind::EnumBody))
        .flat_map(Node::nodes)
        .filter(|node| is_type_decl(node.kind))
}

pub fn declared_types(lexed: &Lexed<'_>, tree: &Node, package: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pending: Vec<(String, &Node)> = Vec::new();
    let prefix = package.join(".");

    for decl in tree.nodes().filter(|node| is_type_decl(node.kind)) {
        pending.push((prefix.clone(), decl));
    }

    while let Some((outer, decl)) = pending.pop() {
        let Some(name) = type_name(lexed, decl) else {
            continue;
        };
        let qualified = if outer.is_empty() {
            name.clone()
        } else {
            format!("{outer}.{name}")
        };

        for member in member_types(decl) {
            pending.push((qualified.clone(), member));
        }

        out.push((name, qualified));
    }

    out.sort();
    out
}

fn annotation_types(
    lexed: &Lexed<'_>,
    tree: &Node,
    package: &[String],
) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    let mut pending: Vec<(String, &Node)> = Vec::new();
    let prefix = package.join(".");

    for decl in tree.nodes().filter(|node| is_type_decl(node.kind)) {
        pending.push((prefix.clone(), decl));
    }

    while let Some((outer, decl)) = pending.pop() {
        let Some(name) = type_name(lexed, decl) else {
            continue;
        };
        let qualified = if outer.is_empty() {
            name
        } else {
            format!("{outer}.{name}")
        };

        if decl.kind == NodeKind::AnnotationDecl {
            out.push((qualified.clone(), element_names(lexed, decl)));
        }

        for member in member_types(decl) {
            pending.push((qualified.clone(), member));
        }
    }
    out
}

fn element_names(lexed: &Lexed<'_>, decl: &Node) -> Vec<String> {
    decl.nodes()
        .filter(|node| node.kind == NodeKind::ClassBody)
        .flat_map(Node::nodes)
        .filter(|node| node.kind == NodeKind::MethodDecl)
        .filter_map(|method| method.direct_tokens().next())
        .map(|token| lexed.text(token).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_top_level_and_nested_annotation_types() {
        let index = AnnotationIndex::from_source(
            "package a.b;\n@interface Column { String name(); int CONSTANT = 1; boolean nullable() default true; }\nclass Outer { @interface Inner { int y(); int x(); } }\n",
        );

        assert_eq!(
            index.elements("a.b.Column"),
            Some(&["name".to_owned(), "nullable".to_owned()][..])
        );
        assert_eq!(
            index.elements("a.b.Outer.Inner"),
            Some(&["y".to_owned(), "x".to_owned()][..])
        );
        assert_eq!(index.elements("a.b.Outer"), None);
    }

    #[test]
    fn conflicting_declarations_resolve_to_nothing() {
        let mut index =
            AnnotationIndex::from_source("package p; @interface A { int a(); int b(); }");

        index.merge(AnnotationIndex::from_source(
            "package p; @interface A { int a(); int b(); }",
        ));

        assert!(index.elements("p.A").is_some());

        index.merge(AnnotationIndex::from_source(
            "package p; @interface A { int b(); int a(); }",
        ));

        assert!(index.elements("p.A").is_none());
        assert!(index.contains("p.A"));
    }

    #[test]
    fn source_roots_strip_the_package_path() {
        let source = "package com.example;\nclass A {}";

        assert_eq!(
            source_root(Path::new("src/main/java/com/example/A.java"), source),
            PathBuf::from("src/main/java")
        );
        assert_eq!(
            source_root(Path::new("elsewhere/A.java"), source),
            PathBuf::from("elsewhere")
        );
        assert_eq!(
            source_root(Path::new("com/example/A.java"), source),
            PathBuf::from(".")
        );
        assert_eq!(
            source_root(Path::new("A.java"), "class A {}"),
            PathBuf::from(".")
        );
    }
}
