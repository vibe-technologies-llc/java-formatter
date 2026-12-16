use std::collections::BTreeMap;

use unicode_width::UnicodeWidthStr;

use super::{Formatter, Placement};
use crate::{
    config::AnnotationOrder,
    java::{
        lexer::TriviaKind,
        syntax::{Child, Node, NodeKind},
    },
};

type SortKey = (usize, String, String);

struct Entry {
    name: String,
    key: SortKey,
}

impl Formatter<'_> {
    pub fn order_annotations<'n>(&self, leading: Vec<&'n Node>) -> Vec<&'n Node> {
        let order = self.style.java.sort_annotations;

        if order == AnnotationOrder::Source || leading.len() < 2 {
            return leading;
        }

        let pinned = self.pinned(&leading);
        let mut ordered = Vec::with_capacity(leading.len());
        let mut stretch = Vec::new();

        for (annotation, pinned) in leading.into_iter().zip(pinned) {
            if pinned {
                ordered.extend(self.sort_stretch(std::mem::take(&mut stretch), order));
                ordered.push(annotation);
            } else {
                stretch.push(annotation);
            }
        }

        ordered.extend(self.sort_stretch(stretch, order));
        ordered
    }

    fn pinned(&self, leading: &[&Node]) -> Vec<bool> {
        let mut pinned = vec![false; leading.len()];

        for (index, annotation) in leading.iter().enumerate() {
            let Some(first) = annotation.first_token() else {
                pinned[index] = true;
                continue;
            };
            let emitted = self.consumed.borrow().contains(&first);

            if !emitted && self.anchored_comment_before(first) {
                pinned[index] = true;

                if index > 0 {
                    pinned[index - 1] = true;
                }
            }
        }
        pinned
    }

    fn anchored_comment_before(&self, token: usize) -> bool {
        self.classify(token).iter().any(|comment| {
            let relocates = comment.placement == Placement::TrailingPrevious
                && comment.trivia.kind == TriviaKind::BlockComment;
            !relocates
        })
    }

    fn sort_stretch<'n>(&self, stretch: Vec<&'n Node>, order: AnnotationOrder) -> Vec<&'n Node> {
        if stretch.len() < 2 {
            return stretch;
        }

        let entries: Vec<Entry> = stretch
            .iter()
            .map(|annotation| self.entry(annotation, order))
            .collect();
        let mut sorted: Vec<usize> = (0..entries.len()).collect();

        sorted.sort_by(|&left, &right| entries[left].key.cmp(&entries[right].key));

        let mut same_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();

        for (index, entry) in entries.iter().enumerate() {
            same_name.entry(&entry.name).or_default().push(index);
        }

        let mut taken: BTreeMap<&str, usize> = BTreeMap::new();

        sorted
            .into_iter()
            .map(|index| {
                let name = entries[index].name.as_str();
                let next = taken.entry(name).or_default();

                let source_index = same_name[name][*next];

                *next += 1;
                stretch[source_index]
            })
            .collect()
    }

    fn entry(&self, annotation: &Node, order: AnnotationOrder) -> Entry {
        let name: String = annotation
            .direct_tokens()
            .skip(1)
            .map(|token| self.text(token))
            .collect();
        let mut flat = String::new();

        self.flat_text(annotation, &mut flat);

        let key = match order {
            AnnotationOrder::Length => (flat.width(), name.clone(), String::new()),

            AnnotationOrder::Alphabetical | AnnotationOrder::Source => {
                let simple = name.rsplit('.').next().unwrap_or_default().to_owned();
                (0, simple, flat)
            }
        };

        Entry { name, key }
    }

    fn flat_text(&self, node: &Node, out: &mut String) {
        for child in &node.children {
            match child {
                Child::Node(inner) => self.flat_text(inner, out),

                Child::Token(token) => {
                    let text = self.text(*token);
                    let spaced = node.kind == NodeKind::Binary
                        || (node.kind == NodeKind::ElementValuePair && text == "=");

                    if spaced {
                        out.push(' ');
                        out.push_str(text);
                        out.push(' ');
                    } else {
                        out.push_str(text);

                        if text == "," {
                            out.push(' ');
                        }
                    }
                }
            }
        }
    }
}
