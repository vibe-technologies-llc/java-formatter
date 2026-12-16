use std::collections::{BTreeSet, HashSet};

use super::{
    javadoc,
    lexer::{Lexed, TokenKind, TriviaKind, lex},
    packages::Packages,
    parser::{Recovery, parse_with},
    rewrite::{
        modifiers,
        wildcards::{Import, Scope, used_names},
    },
    syntax::{Child, Node, NodeKind},
};
use crate::{
    config::{AnnotationOrder, JavaStyle, TrailingCommas},
    error::UnsafeReason,
};

const BODY_OWNERS: [NodeKind; 5] = [
    NodeKind::IfStmt,
    NodeKind::WhileStmt,
    NodeKind::ForStmt,
    NodeKind::ForEachStmt,
    NodeKind::DoStmt,
];

pub fn check(
    input: &Lexed<'_>,
    tree: &Node,
    output: &str,
    java: &JavaStyle,
    recovery: Recovery,
) -> Result<(), UnsafeReason> {
    check_with(input, tree, output, java, recovery, None)
}

pub fn check_with(
    input: &Lexed<'_>,
    tree: &Node,
    output: &str,
    java: &JavaStyle,
    recovery: Recovery,
    packages: Option<&Packages>,
) -> Result<(), UnsafeReason> {
    let formatted = lex(output);

    if formatted.unterminated.is_some() {
        return Err(UnsafeReason::OutputDoesNotParse);
    }

    let formatted_tree =
        parse_with(&formatted, recovery).map_err(|_| UnsafeReason::OutputDoesNotParse)?;

    let before = Canonical::of(input, tree, java);
    let after = Canonical::of(&formatted, &formatted_tree, java);

    if let Some(index) = before
        .tokens
        .iter()
        .zip(&after.tokens)
        .position(|(left, right)| left.0 != right.0)
        .or_else(|| {
            (before.tokens.len() != after.tokens.len())
                .then(|| before.tokens.len().min(after.tokens.len()))
        })
    {
        let line = before
            .tokens
            .get(index)
            .map_or(1, |(_, token)| input.line_of(input.tokens[*token].start));

        return Err(UnsafeReason::TokensChanged { line });
    }

    if !after.imports.is_subset(&before.imports) {
        let Some(packages) = packages else {
            return Err(UnsafeReason::TokensChanged { line: 1 });
        };

        Scope::new(input, tree, packages)
            .check(
                &before.declared_imports,
                &after.declared_imports,
                &used_names(input, tree),
            )
            .map_err(|name| UnsafeReason::ImportResolutionChanged { name })?;
    }

    if comments(input, java) != comments(&formatted, java) {
        return Err(UnsafeReason::CommentsChanged);
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommentKey {
    Text(String),
    Javadoc(Vec<javadoc::Piece>),
}

pub fn comments(lexed: &Lexed<'_>, java: &JavaStyle) -> Vec<CommentKey> {
    let mut out: Vec<CommentKey> = lexed
        .trivia
        .iter()
        .filter(|trivia| trivia.kind != TriviaKind::Whitespace)
        .map(|trivia| {
            let text = lexed.trivia_text(trivia);
            let reflowed = (java.javadoc_reflow && trivia.kind == TriviaKind::BlockComment)
                .then(|| javadoc::canonical(text))
                .flatten();

            reflowed.map_or_else(
                || CommentKey::Text(text.lines().map(str::trim).collect::<Vec<_>>().join("\n")),
                CommentKey::Javadoc,
            )
        })
        .collect();

    out.sort_unstable();
    out
}

fn sort_by_text(groups: &mut [Vec<(String, usize)>]) {
    groups.sort_by(|left, right| {
        left.iter()
            .map(|(text, _)| text)
            .cmp(right.iter().map(|(text, _)| text))
    });
}

struct Rules<'a> {
    java: &'a JavaStyle,
    redundant: HashSet<usize>,
}

struct Canonical {
    tokens: Vec<(String, usize)>,
    imports: BTreeSet<String>,
    declared_imports: Vec<Import>,
}

impl Canonical {
    fn of(lexed: &Lexed<'_>, tree: &Node, java: &JavaStyle) -> Self {
        let rules = Rules {
            java,
            redundant: modifiers::plan(lexed, tree, java),
        };
        let mut canonical = Self {
            tokens: Vec::new(),
            imports: BTreeSet::new(),
            declared_imports: Vec::new(),
        };

        canonical.walk(lexed, tree, &rules);
        canonical.drop_trailing_commas(java);
        canonical
    }

    fn drop_trailing_commas(&mut self, java: &JavaStyle) {
        if java.trailing_commas == TrailingCommas::Preserve {
            return;
        }

        let texts: Vec<&str> = self.tokens.iter().map(|(text, _)| text.as_str()).collect();
        let keep: Vec<bool> = texts
            .iter()
            .enumerate()
            .map(|(index, text)| {
                !(*text == "," && matches!(texts.get(index + 1), Some(&("}" | ";"))))
            })
            .collect();
        let mut keep = keep.into_iter();

        self.tokens.retain(|_| keep.next().unwrap_or(true));
    }

    fn push(&mut self, lexed: &Lexed<'_>, token: usize) {
        if lexed.kind(token) == TokenKind::Eof {
            return;
        }

        let text = lexed.text(token);
        let text = if lexed.kind(token) == TokenKind::IntLit && text.ends_with('l') {
            format!("{}L", &text[..text.len() - 1])
        } else {
            text.to_owned()
        };

        self.tokens.push((text, token));
    }

    fn isolated(lexed: &Lexed<'_>, node: &Node, rules: &Rules<'_>) -> Vec<(String, usize)> {
        let mut inner = Self {
            tokens: Vec::new(),
            imports: BTreeSet::new(),
            declared_imports: Vec::new(),
        };

        inner.walk(lexed, node, rules);
        inner.tokens
    }

    fn sorted_pairs(&mut self, lexed: &Lexed<'_>, args: &Node, rules: &Rules<'_>) -> bool {
        let pairs: Vec<&Node> = args.nodes().collect();

        if pairs.len() < 2
            || pairs
                .iter()
                .any(|pair| pair.kind != NodeKind::ElementValuePair)
        {
            return false;
        }

        let mut canonical: Vec<Vec<(String, usize)>> = pairs
            .iter()
            .map(|pair| Self::isolated(lexed, pair, rules))
            .collect();

        sort_by_text(&mut canonical);

        let mut separators = args.direct_tokens();

        if let Some(open) = separators.next() {
            self.push(lexed, open);
        }

        for pair in canonical {
            self.tokens.extend(pair);

            if let Some(separator) = separators.next() {
                self.push(lexed, separator);
            }
        }

        for rest in separators {
            self.push(lexed, rest);
        }
        true
    }

    fn walk(&mut self, lexed: &Lexed<'_>, node: &Node, rules: &Rules<'_>) {
        let java = rules.java;

        match node.kind {
            NodeKind::ImportDecl => {
                let text: Vec<&str> = node
                    .tokens()
                    .into_iter()
                    .map(|token| lexed.text(token))
                    .collect();

                self.imports.insert(text.join(" "));
                self.declared_imports.push(Import::of(lexed, node));
                return;
            }

            NodeKind::Modifiers => {
                let mut keywords = Vec::new();
                let mut leading = Vec::new();
                let mut after_keyword = false;

                for child in &node.children {
                    match child {
                        Child::Node(annotation)
                            if !after_keyword
                                && java.sort_annotations != AnnotationOrder::Source =>
                        {
                            leading.push(Self::isolated(lexed, annotation, rules));
                        }

                        Child::Node(annotation) => self.walk(lexed, annotation, rules),

                        Child::Token(token) => {
                            let text = lexed.text(*token);

                            after_keyword = true;

                            let dropped = (text == "final" && java.adds_final())
                                || rules.redundant.contains(token);

                            if !dropped {
                                keywords.push((text.to_owned(), *token));
                            }
                        }
                    }
                }

                sort_by_text(&mut leading);
                keywords.sort();
                self.tokens.extend(leading.into_iter().flatten());
                self.tokens.extend(keywords);
                return;
            }

            _ => {}
        }

        if java.sort_annotation_elements
            && node.kind == NodeKind::AnnotationArgs
            && self.sorted_pairs(lexed, node, rules)
        {
            return;
        }

        let owner = java.add_braces && BODY_OWNERS.contains(&node.kind);

        for child in &node.children {
            match child {
                Child::Token(token) => self.push(lexed, *token),

                Child::Node(inner)
                    if owner && inner.kind == NodeKind::Block && inner.nodes().count() == 1 =>
                {
                    for statement in inner.nodes() {
                        self.walk(lexed, statement, rules);
                    }
                }

                Child::Node(inner) => self.walk(lexed, inner, rules),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Style,
        java::{parser::parse, rewrite::wildcards},
    };

    fn verdict(input: &str, output: &str, remove: &str) -> Result<(), UnsafeReason> {
        let style =
            Style::with_settings("test", [("java.remove-redundant-modifiers", remove)]).unwrap();
        let lexed = lex(input);
        let tree = parse(&lexed).unwrap();

        check(&lexed, &tree, output, &style.java, Recovery::Off)
    }

    fn javadoc_verdict(input: &str, output: &str, reflow: &str) -> Result<(), UnsafeReason> {
        let style = Style::with_settings("test", [("java.javadoc-reflow", reflow)]).unwrap();
        let wrap = |comment: &str| format!("{comment}\nclass A {{}}\n");
        let input = wrap(input);
        let lexed = lex(&input);
        let tree = parse(&lexed).unwrap();

        check(&lexed, &tree, &wrap(output), &style.java, Recovery::Off)
    }

    #[test]
    fn a_reflowed_javadoc_is_safe_only_with_the_setting() {
        let input = "/**\n * One two\n * three.\n * <p>\n * Four.\n * <pre>\n *   code\n * </pre>\n * @param a the a\n */";
        let output = "/**\n * One two three.\n *\n * <p>Four.\n * <pre>\n *   code\n * </pre>\n *\n * @param a the a\n */";

        assert_eq!(javadoc_verdict(input, output, "true"), Ok(()));
        assert!(javadoc_verdict(input, output, "false").is_err());
    }

    #[test]
    fn a_reflow_that_loses_or_moves_text_is_unsafe() {
        let input = "/**\n * One two three.\n * <pre>\n *   code  here\n * </pre>\n */";
        let outputs = [
            "/**\n * One two.\n * <pre>\n *   code  here\n * </pre>\n */",
            "/**\n * Two one three.\n * <pre>\n *   code  here\n * </pre>\n */",
            "/**\n * One two three.\n * <pre>\n * code here\n * </pre>\n */",
            "/**\n * One two three. <pre>\n *   code  here\n * </pre>\n */",
            "/* One two three.\n * <pre>\n *   code  here\n * </pre>\n */",
        ];

        for output in outputs {
            assert!(javadoc_verdict(input, output, "true").is_err(), "{output}");
        }
    }

    #[test]
    fn changed_imports_must_bind_every_used_name_to_the_same_type() {
        let input = "package app;\nimport java.util.*;\nclass A { List a; }";
        let packages = wildcards::tests::packages(&[input]);
        let java = Style::default().java;
        let lexed = lex(input);
        let tree = parse(&lexed).unwrap();

        let verdict = |output: &str, packages: Option<&Packages>| {
            check_with(&lexed, &tree, output, &java, Recovery::Off, packages)
        };

        assert_eq!(
            verdict(
                "package app;\nimport java.util.List;\nclass A { List a; }",
                Some(&packages)
            ),
            Ok(())
        );
        assert_eq!(
            verdict(
                "package app;\nimport java.awt.List;\nclass A { List a; }",
                Some(&packages)
            ),
            Err(UnsafeReason::ImportResolutionChanged {
                name: "List".to_owned()
            })
        );
        assert_eq!(
            verdict(
                "package app;\nimport java.util.List;\nimport static java.util.Map.of;\nclass A { List a; }",
                Some(&packages)
            ),
            Err(UnsafeReason::ImportResolutionChanged {
                name: "java.util.Map.of".to_owned()
            })
        );
        assert_eq!(
            verdict(
                "package app;\nimport java.util.List;\nclass A { List a; }",
                None
            ),
            Err(UnsafeReason::TokensChanged { line: 1 })
        );
    }

    #[test]
    fn static_member_types_take_part_in_the_import_check() {
        let input = "package app;\nimport java.util.*;\nimport static lib.Holder.*;\nclass A { List a; Color c; }";
        let holder = "package lib;\npublic class Holder {\n    public static class Color {}\n}\n";

        let packages = wildcards::tests::packages(&[input, holder]);
        let java = Style::default().java;
        let lexed = lex(input);
        let tree = parse(&lexed).unwrap();

        let verdict = |imports: &str| {
            let output = format!("package app;\n{imports}\nclass A {{ List a; Color c; }}");

            check_with(
                &lexed,
                &tree,
                &output,
                &java,
                Recovery::Off,
                Some(&packages),
            )
        };

        assert_eq!(
            verdict("import java.util.List;\nimport static lib.Holder.*;"),
            Ok(())
        );
        assert_eq!(
            verdict("import java.util.List;\nimport java.awt.*;\nimport static lib.Holder.*;"),
            Err(UnsafeReason::ImportResolutionChanged {
                name: "Color".to_owned()
            })
        );
        assert_eq!(
            verdict("import java.util.List;"),
            Err(UnsafeReason::ImportResolutionChanged {
                name: "lib.Holder.*".to_owned()
            })
        );
    }

    #[test]
    fn removing_implied_modifiers_is_safe_only_with_the_setting() {
        let input = "interface I { public static final int X = 1; public abstract void m(); }";
        let output = "interface I { int X = 1; void m(); }";

        assert_eq!(verdict(input, output, "true"), Ok(()));
        assert!(verdict(input, output, "false").is_err());
    }

    #[test]
    fn removing_a_modifier_that_is_not_implied_is_unsafe() {
        let cases = [
            ("class A { public void m() {} }", "class A { void m() {} }"),
            ("class A { static class C {} }", "class A { class C {} }"),
            ("class A { final void m() {} }", "class A { void m() {} }"),
            (
                "interface I { private void m() {} }",
                "interface I { void m() {} }",
            ),
            (
                "interface I { static void m() {} }",
                "interface I { void m() {} }",
            ),
            (
                "enum E { X {}; final void m() {} }",
                "enum E { X {}; void m() {} }",
            ),
        ];

        for (input, output) in cases {
            assert!(verdict(input, output, "true").is_err(), "{input}");
        }
    }
}
