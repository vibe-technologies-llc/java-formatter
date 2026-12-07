use std::collections::BTreeSet;

use super::{
    lexer::{Lexed, TokenKind, TriviaKind, lex},
    parser::{Recovery, parse_with},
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
        return Err(UnsafeReason::TokensChanged { line: 1 });
    }
    if comments(input) != comments(&formatted) {
        return Err(UnsafeReason::CommentsChanged);
    }
    Ok(())
}

pub fn comments(lexed: &Lexed<'_>) -> Vec<String> {
    let mut out: Vec<String> = lexed
        .trivia
        .iter()
        .filter(|trivia| trivia.kind != TriviaKind::Whitespace)
        .map(|trivia| {
            lexed
                .trivia_text(trivia)
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("\n")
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

struct Canonical {
    tokens: Vec<(String, usize)>,
    imports: BTreeSet<String>,
}

impl Canonical {
    fn of(lexed: &Lexed<'_>, tree: &Node, java: &JavaStyle) -> Self {
        let mut canonical = Self {
            tokens: Vec::new(),
            imports: BTreeSet::new(),
        };

        canonical.walk(lexed, tree, java);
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

    fn isolated(lexed: &Lexed<'_>, node: &Node, java: &JavaStyle) -> Vec<(String, usize)> {
        let mut inner = Self {
            tokens: Vec::new(),
            imports: BTreeSet::new(),
        };

        inner.walk(lexed, node, java);
        inner.tokens
    }

    fn sorted_pairs(&mut self, lexed: &Lexed<'_>, args: &Node, java: &JavaStyle) -> bool {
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
            .map(|pair| Self::isolated(lexed, pair, java))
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

    fn walk(&mut self, lexed: &Lexed<'_>, node: &Node, java: &JavaStyle) {
        match node.kind {
            NodeKind::ImportDecl => {
                let text: Vec<&str> = node
                    .tokens()
                    .into_iter()
                    .map(|token| lexed.text(token))
                    .collect();

                self.imports.insert(text.join(" "));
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
                            leading.push(Self::isolated(lexed, annotation, java));
                        }
                        Child::Node(annotation) => self.walk(lexed, annotation, java),
                        Child::Token(token) => {
                            let text = lexed.text(*token);

                            after_keyword = true;

                            let dropped = text == "final" && java.adds_final();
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
            && self.sorted_pairs(lexed, node, java)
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
                        self.walk(lexed, statement, java);
                    }
                }
                Child::Node(inner) => self.walk(lexed, inner, java),
            }
        }
    }
}
