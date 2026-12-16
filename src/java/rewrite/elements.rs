use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{
    Context,
    config::JavaStyle,
    dependencies::Found,
    java::{
        index::{AnnotationIndex, declared_types, package_name},
        lexer::{Lexed, TriviaKind},
        syntax::{Node, NodeKind},
    },
};

const IMPLICIT_PACKAGE: &str = "java.lang";

pub type ElementOrders = HashMap<usize, Vec<usize>>;

pub fn plan(
    lexed: &Lexed<'_>,
    tree: &Node,
    java: &JavaStyle,
    context: &Context<'_>,
) -> ElementOrders {
    let mut orders = ElementOrders::new();

    if !java.sort_annotation_elements {
        return orders;
    }

    let mut own = AnnotationIndex::default();

    own.add_tree(lexed, tree);

    let sources = Sources {
        own: &own,
        shared: context.annotations,
        configured: &java.annotation_elements,
        library: context.library,
    };
    let scope = Scope::of(lexed, tree, sources);

    tree.walk(&mut |node| {
        if node.kind == NodeKind::Annotation
            && let Some((open, order)) = scope.order(node)
        {
            orders.insert(open, order);
        }
    });
    orders
}

#[derive(Clone, Copy)]
struct Sources<'a> {
    own: &'a AnnotationIndex,
    shared: &'a AnnotationIndex,
    configured: &'a BTreeMap<String, Vec<String>>,
    library: Option<&'a crate::dependencies::Library>,
}

impl Sources<'_> {
    fn find(&self, qualified: &str) -> Option<Found> {
        for index in [self.own, self.shared] {
            if index.contains(qualified) {
                return Some(
                    index
                        .elements(qualified)
                        .map_or(Found::Conflicting, |elements| {
                            Found::Elements(elements.into())
                        }),
                );
            }
        }

        if let Some(elements) = self.configured.get(qualified) {
            return Some(Found::Elements(elements.as_slice().into()));
        }
        self.library?.lookup(qualified)
    }
}

struct Scope<'a> {
    lexed: &'a Lexed<'a>,
    sources: Sources<'a>,
    package: String,
    named: BTreeMap<String, BTreeSet<String>>,
    on_demand: Vec<String>,
}

impl<'a> Scope<'a> {
    fn of(lexed: &'a Lexed<'a>, tree: &Node, sources: Sources<'a>) -> Self {
        let package = package_name(lexed, tree);
        let mut named: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut on_demand = vec![IMPLICIT_PACKAGE.to_owned()];

        for (simple, qualified) in declared_types(lexed, tree, &package) {
            named.entry(simple).or_default().insert(qualified);
        }

        for import in tree.children_of(NodeKind::ImportDecl) {
            let texts: Vec<&str> = import
                .tokens()
                .into_iter()
                .map(|token| lexed.text(token))
                .filter(|text| !matches!(*text, "import" | "static" | ";"))
                .collect();

            if texts.first() == Some(&"module") && texts.len() > 1 {
                continue;
            }

            let name = texts.concat();

            if let Some(prefix) = name.strip_suffix(".*") {
                on_demand.push(prefix.to_owned());
            } else if let Some((_, simple)) = name.rsplit_once('.') {
                named
                    .entry(simple.to_owned())
                    .or_default()
                    .insert(name.clone());
            }
        }

        Self {
            lexed,
            sources,
            package: package.join("."),
            named,
            on_demand,
        }
    }

    fn order(&self, annotation: &Node) -> Option<(usize, Vec<usize>)> {
        let args = annotation.child(NodeKind::AnnotationArgs)?;
        let pairs: Vec<&Node> = args.nodes().collect();

        if pairs.len() < 2
            || pairs
                .iter()
                .any(|pair| pair.kind != NodeKind::ElementValuePair)
        {
            return None;
        }

        let tokens = args.tokens();
        let commented = tokens[1..].iter().any(|token| {
            self.lexed
                .leading_trivia(*token)
                .iter()
                .any(|trivia| trivia.kind != TriviaKind::Whitespace)
        });

        if commented {
            return None;
        }

        let written: String = annotation
            .direct_tokens()
            .skip(1)
            .map(|token| self.lexed.text(token))
            .collect();
        let elements = self.resolve(&written)?;
        let mut positions = Vec::with_capacity(pairs.len());

        for pair in &pairs {
            let name = self.lexed.text(pair.direct_tokens().next()?);

            positions.push(elements.iter().position(|element| element == name)?);
        }

        let distinct: BTreeSet<usize> = positions.iter().copied().collect();

        if distinct.len() != positions.len() {
            return None;
        }

        let mut order: Vec<usize> = (0..pairs.len()).collect();

        order.sort_by_key(|&index| positions[index]);

        if order.iter().enumerate().all(|(slot, &index)| slot == index) {
            return None;
        }
        Some((tokens[0], order))
    }

    fn resolve(&self, written: &str) -> Option<Vec<String>> {
        let (first, rest) = match written.split_once('.') {
            Some((first, rest)) => (first, Some(rest)),
            None => (written, None),
        };
        let qualify = |outer: &str| match rest {
            Some(rest) => format!("{outer}.{rest}"),
            None => outer.to_owned(),
        };

        if let Some(candidates) = self.named.get(first) {
            let mut candidates = candidates.iter();

            let only = candidates.next()?;

            if candidates.next().is_some() {
                return None;
            }

            return self.elements(&qualify(only));
        }

        let in_package = if self.package.is_empty() {
            written.to_owned()
        } else {
            format!("{}.{written}", self.package)
        };

        if self.contains(&in_package) {
            return self.elements(&in_package);
        }

        let imported: BTreeSet<String> = self
            .on_demand
            .iter()
            .map(|prefix| format!("{prefix}.{written}"))
            .filter(|qualified| self.contains(qualified))
            .collect();

        if !imported.is_empty() {
            let mut imported = imported.iter();

            let only = imported.next()?;

            if imported.next().is_some() {
                return None;
            }

            return self.elements(only);
        }

        if rest.is_some() && self.contains(written) {
            return self.elements(written);
        }
        None
    }

    fn contains(&self, qualified: &str) -> bool {
        self.sources.find(qualified).is_some()
    }

    fn elements(&self, qualified: &str) -> Option<Vec<String>> {
        match self.sources.find(qualified)? {
            Found::Elements(elements) => Some(elements.to_vec()),
            Found::Conflicting => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Style,
        java::{lexer::lex, parser::parse},
    };

    fn orders(source: &str, shared: &AnnotationIndex) -> Vec<Vec<String>> {
        orders_with(source, shared, &[])
    }

    fn orders_with(
        source: &str,
        shared: &AnnotationIndex,
        configured: &[(&str, &[&str])],
    ) -> Vec<Vec<String>> {
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap();
        let mut java = Style::default().java;

        java.sort_annotation_elements = true;
        java.annotation_elements = configured
            .iter()
            .map(|(name, elements)| {
                (
                    (*name).to_owned(),
                    elements
                        .iter()
                        .map(|element| (*element).to_owned())
                        .collect(),
                )
            })
            .collect();

        let context = Context {
            annotations: shared,
            ..Context::default()
        };
        let plan = plan(&lexed, &tree, &java, &context);
        let mut found = Vec::new();

        tree.walk(&mut |node| {
            if node.kind == NodeKind::AnnotationArgs
                && let Some(order) = node.first_token().and_then(|open| plan.get(&open))
            {
                let pairs: Vec<&Node> = node.nodes().collect();

                found.push(
                    order
                        .iter()
                        .map(|index| {
                            lexed
                                .text(pairs[*index].direct_tokens().next().unwrap())
                                .to_owned()
                        })
                        .collect(),
                );
            }
        });
        found
    }

    const COLUMN: &str = "package lib; public @interface Column { String name(); boolean nullable(); int length(); }";

    #[test]
    fn same_file_types_are_resolved() {
        let source = "@interface A { int x(); int y(); }\nclass C { @A(y = 1, x = 2) int f; }";

        assert_eq!(
            orders(source, &AnnotationIndex::default()),
            vec![vec!["x", "y"]]
        );
    }

    #[test]
    fn imported_and_on_demand_types_are_resolved() {
        let shared = AnnotationIndex::from_source(COLUMN);
        let single = "import lib.Column;\nclass C { @Column(length = 3, name = \"n\") int f; }";
        let wildcard = "import lib.*;\nclass C { @Column(nullable = true, name = \"n\") int f; }";
        let qualified = "class C { @lib.Column(length = 3, nullable = true) int f; }";

        assert_eq!(orders(single, &shared), vec![vec!["name", "length"]]);
        assert_eq!(orders(wildcard, &shared), vec![vec!["name", "nullable"]]);
        assert_eq!(orders(qualified, &shared), vec![vec!["nullable", "length"]]);
    }

    #[test]
    fn unresolvable_or_unsafe_lists_are_left_alone() {
        let shared = AnnotationIndex::from_source(COLUMN);
        let elsewhere = "import other.Column;\nimport lib.*;\nclass C { @Column(length = 3, name = \"n\") int f; }";
        let shorthand = "import lib.Column;\nclass C { @Column(3) int f; }";
        let commented =
            "import lib.Column;\nclass C { @Column(length = 3, /* c */ name = \"n\") int f; }";
        let duplicate =
            "import lib.Column;\nclass C { @Column(length = 3, name = \"n\", length = 4) int f; }";
        let unknown = "import lib.Column;\nclass C { @Column(length = 3, size = 4) int f; }";

        for source in [elsewhere, shorthand, commented, duplicate, unknown] {
            assert_eq!(
                orders(source, &shared),
                Vec::<Vec<String>>::new(),
                "{source}"
            );
        }
    }

    #[test]
    fn the_same_package_wins_over_on_demand_imports() {
        let mut shared =
            AnnotationIndex::from_source("package app; @interface Column { int b(); int a(); }");

        shared.merge(AnnotationIndex::from_source(COLUMN));

        let source = "package app;\nimport lib.*;\nclass C { @Column(a = 1, b = 2) int f; }";

        assert_eq!(orders(source, &shared), vec![vec!["b", "a"]]);
    }

    #[test]
    fn ambiguous_on_demand_imports_are_left_alone() {
        let mut shared = AnnotationIndex::from_source(COLUMN);

        shared.merge(AnnotationIndex::from_source(
            "package other; @interface Column { int length(); String name(); }",
        ));

        let source =
            "import lib.*;\nimport other.*;\nclass C { @Column(length = 3, name = \"n\") int f; }";

        assert_eq!(orders(source, &shared), Vec::<Vec<String>>::new());
    }

    #[test]
    fn the_configured_table_orders_types_no_source_declares() {
        let source = "import jakarta.persistence.Column;\nclass C { @Column(nullable = false, name = \"n\") int f; @jakarta.persistence.Table(schema = \"s\", name = \"t\") int g; }";
        let configured: &[(&str, &[&str])] = &[
            ("jakarta.persistence.Column", &["name", "nullable"]),
            ("jakarta.persistence.Table", &["name", "catalog", "schema"]),
        ];

        assert_eq!(
            orders_with(source, &AnnotationIndex::default(), configured),
            vec![vec!["name", "nullable"], vec!["name", "schema"]]
        );
    }

    #[test]
    fn a_declaration_in_the_source_root_wins_over_the_configured_table() {
        let shared = AnnotationIndex::from_source(COLUMN);
        let source = "import lib.Column;\nclass C { @Column(length = 3, name = \"n\") int f; }";
        let configured: &[(&str, &[&str])] = &[("lib.Column", &["length", "name"])];

        assert_eq!(
            orders_with(source, &shared, configured),
            vec![vec!["name", "length"]]
        );
    }
}
