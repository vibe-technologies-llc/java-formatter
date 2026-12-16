mod annotations;
mod comments;
mod decl;
mod expr;
mod ranges;
mod stmt;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

pub use self::comments::Placement;
use crate::{
    Context,
    config::Style,
    doc::{Doc, PrintOptions, print},
    java::{
        lexer::{Lexed, TokenKind},
        rewrite::{
            elements::{self, ElementOrders},
            finals,
            imports::ImportPlan,
            modifiers, off_regions,
        },
        syntax::{Node, NodeKind},
    },
};

pub struct Formatter<'a> {
    pub lexed: &'a Lexed<'a>,
    pub style: &'a Style,
    finals: HashSet<usize>,
    redundant: HashSet<usize>,
    elements: ElementOrders,
    regions: Vec<(u32, u32)>,
    imports: ImportPlan,
    consumed: RefCell<HashSet<usize>>,
    detached: RefCell<HashMap<usize, bool>>,
}

pub fn format_tree(lexed: &Lexed<'_>, tree: &Node, style: &Style, context: &Context<'_>) -> String {
    let formatter = Formatter {
        lexed,
        style,
        finals: finals::plan(lexed, tree, &style.java),
        redundant: modifiers::plan(lexed, tree, &style.java),
        elements: elements::plan(lexed, tree, &style.java, context),
        regions: off_regions(lexed),
        imports: ImportPlan::build(lexed, tree, &style.java, context.packages),
        consumed: RefCell::default(),
        detached: RefCell::default(),
    };

    if let Some(lines) = context.lines {
        return formatter.ranges(tree, lines);
    }

    let doc = formatter.unit(tree);
    let printed = print(&doc, &formatter.print_options());

    let trimmed = printed.trim_end_matches([' ', '\t', '\n']);
    let body = trimmed.trim_start_matches('\n');
    if body.is_empty() {
        String::new()
    } else {
        format!("{body}\n")
    }
}

impl Formatter<'_> {
    fn print_options(&self) -> PrintOptions {
        PrintOptions {
            max_width: self.style.max_width,
            indent_width: self.style.indent_width,
            continuation_width: self.style.continuation_width,
            use_tabs: self.style.use_tabs,
        }
    }

    pub fn text(&self, token: usize) -> &str {
        self.lexed.text(token)
    }

    pub fn tok(&self, token: usize) -> Doc {
        if self.consumed.borrow().contains(&token) {
            return self.bare(token);
        }
        Doc::concat([self.leading(token), self.bare(token)])
    }

    pub fn tok_split(&self, token: usize) -> (Doc, Doc) {
        let leading = if self.consumed.borrow().contains(&token) {
            Doc::Nil
        } else {
            self.leading(token)
        };
        (
            Doc::concat([leading, self.token_text(token)]),
            self.trailing(token),
        )
    }

    pub fn take_leading(&self, node: &Node) -> Doc {
        let Some(first) = node.first_token() else {
            return Doc::Nil;
        };

        if !self.consumed.borrow_mut().insert(first) {
            return Doc::Nil;
        }
        self.leading(first)
    }

    pub fn item(&self, node: &Node, format: impl FnOnce(&Node) -> Doc) -> Doc {
        if let Some(span) = self.verbatim_span(node) {
            return self.verbatim(span);
        }

        let leading = self.take_leading(node);
        Doc::concat([leading, format(node)])
    }

    pub fn bare(&self, token: usize) -> Doc {
        Doc::concat([self.token_text(token), self.trailing(token)])
    }

    fn token_text(&self, token: usize) -> Doc {
        let text = self.lexed.text(token);
        match self.lexed.kind(token) {
            TokenKind::TextBlock => Doc::verbatim(text),

            TokenKind::IntLit if self.style.java.uppercase_long_suffix && text.ends_with('l') => {
                Doc::text(format!(
                    "{}L{}",
                    &text[..text.len() - 1],
                    self.dot_gap(token)
                ))
            }

            _ if self.dot_gap(token).is_empty() => Doc::text(text),
            _ => Doc::text(format!("{text} ")),
        }
    }

    fn dot_gap(&self, token: usize) -> &'static str {
        let joinable = match self.lexed.kind(token) {
            TokenKind::IntLit => true,
            TokenKind::FloatLit => self.lexed.text(token).ends_with('.'),
            _ => false,
        };
        let dot = token + 1;
        let member_access = dot < self.lexed.eof()
            && self.lexed.text(dot) == "."
            && self.lexed.comments_before(dot).next().is_none();

        if joinable && member_access { " " } else { "" }
    }

    pub fn element_order(&self, open: usize) -> Option<&[usize]> {
        self.elements.get(&open).map(Vec::as_slice)
    }

    pub fn wants_final(&self, type_token: usize) -> bool {
        self.finals.contains(&type_token)
    }

    pub fn verbatim_span(&self, node: &Node) -> Option<(usize, usize)> {
        let broken = node.kind == NodeKind::Error;

        if self.regions.is_empty() && !broken {
            return None;
        }

        let first = node.first_token()?;
        let last = node.last_token()?;
        let token_start = self.lexed.tokens[first].start;
        let token_end = self.lexed.tokens[last].end;

        let overlaps = self.regions.iter().any(|&(region_start, region_end)| {
            let nested = region_start >= token_start && region_end <= token_end;
            region_start < token_end && region_end > token_start && !nested
        });
        (overlaps || broken).then(|| self.extended_span(first, last))
    }

    pub fn extended_span(&self, first: usize, last: usize) -> (usize, usize) {
        let start = self
            .classify(first)
            .iter()
            .filter(|comment| comment.placement != Placement::TrailingPrevious)
            .map(|comment| comment.trivia.start)
            .min()
            .unwrap_or(self.lexed.tokens[first].start);
        let end = self
            .classify(last + 1)
            .iter()
            .filter(|comment| comment.placement == Placement::TrailingPrevious)
            .map(|comment| comment.trivia.end)
            .max()
            .unwrap_or(self.lexed.tokens[last].end);

        (start as usize, end as usize)
    }

    pub fn verbatim(&self, span: (usize, usize)) -> Doc {
        Doc::concat([
            Doc::BreakParent,
            Doc::verbatim(&self.lexed.source[span.0..span.1]),
        ])
    }

    pub fn items(&self, entries: Vec<(Doc, usize)>) -> Doc {
        let mut parts = Vec::new();

        for (index, (doc, blank_lines)) in entries.into_iter().enumerate() {
            if index > 0 {
                parts.push(Doc::hardline());

                for _ in 0..blank_lines {
                    parts.push(Doc::hardline());
                }
            }

            parts.push(doc);
        }
        Doc::concat(parts)
    }

    pub fn source_blank_lines(&self, node: &Node) -> usize {
        node.first_token()
            .map_or(0, |token| self.blank_lines_before_token(token))
    }
}
