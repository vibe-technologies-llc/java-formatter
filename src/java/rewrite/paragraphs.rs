use std::collections::BTreeSet;

use crate::java::{
    lexer::Lexed,
    syntax::{Child, Node, NodeKind},
};

const ASSERTION_PREFIXES: [&str; 2] = ["assert", "verify"];
const ASSERTION_NAMES: [&str; 1] = ["fail"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatementKind {
    Binding,
    Assertion,
    Item,
    Other,
}

struct Placed {
    kind: StatementKind,
    bound: Vec<String>,
    reads: BTreeSet<String>,
    receivers: BTreeSet<String>,
    subject: Option<String>,
    verbatim: bool,
}

pub struct Paragraphs<'a> {
    lexed: &'a Lexed<'a>,
    enabled: bool,
    group: BTreeSet<String>,
    previous: Option<Placed>,
}

impl<'a> Paragraphs<'a> {
    pub fn new(lexed: &'a Lexed<'a>, enabled: bool) -> Self {
        Self {
            lexed,
            enabled,
            group: BTreeSet::new(),
            previous: None,
        }
    }

    pub fn next(&mut self, statement: &Node, adjacent: bool, verbatim: bool) -> bool {
        if !self.enabled {
            return false;
        }

        let current = self.place(statement, verbatim);
        let separate = match self.previous.take() {
            None => false,

            Some(above) => {
                if above.kind == StatementKind::Binding {
                    self.group.extend(above.bound.iter().cloned());
                } else {
                    self.group.clear();
                }
                if !adjacent || above.verbatim || current.verbatim {
                    self.group.clear();
                    false
                } else if separates(&above, &current, &self.group) {
                    self.group.clear();
                    true
                } else {
                    false
                }
            }
        };

        self.previous = Some(current);
        separate
    }

    fn place(&self, statement: &Node, verbatim: bool) -> Placed {
        let kind = self.kind_of(statement);
        let mut placed = Placed {
            kind,
            bound: Vec::new(),
            reads: BTreeSet::new(),
            receivers: BTreeSet::new(),
            subject: None,
            verbatim,
        };

        if kind != StatementKind::Binding {
            return placed;
        }

        let declarators: Vec<&Node> = statement.children_of(NodeKind::VarDeclarator).collect();

        for declarator in &declarators {
            let mut tokens = declarator.direct_tokens();

            if let Some(name) = tokens.next() {
                placed.bound.push(self.lexed.text(name).to_owned());
            }

            for init in declarator
                .nodes()
                .filter(|node| node.kind != NodeKind::Dims)
            {
                self.collect_reads(init, &mut placed.reads, &mut placed.receivers);
            }
        }

        if let [only] = declarators.as_slice()
            && only.nodes().any(|init| init.kind == NodeKind::NewObject)
        {
            placed.subject = placed.bound.first().cloned();
        }
        placed
    }

    fn collect_reads(
        &self,
        node: &Node,
        reads: &mut BTreeSet<String>,
        receivers: &mut BTreeSet<String>,
    ) {
        node.walk(&mut |inner| {
            if inner.kind == NodeKind::Name
                && let Some(token) = inner.first_token()
            {
                reads.insert(self.lexed.text(token).to_owned());
            }

            if inner.kind == NodeKind::MethodCall
                && let Some(Child::Node(receiver)) = inner.children.first()
                && receiver.kind == NodeKind::Name
                && let Some(token) = receiver.first_token()
            {
                receivers.insert(self.lexed.text(token).to_owned());
            }
        });
    }

    fn kind_of(&self, statement: &Node) -> StatementKind {
        match statement.kind {
            NodeKind::LocalVar => StatementKind::Binding,
            NodeKind::LocalClass => StatementKind::Item,
            NodeKind::AssertStmt => StatementKind::Assertion,

            NodeKind::ExprStmt => {
                let assertion = statement
                    .nodes()
                    .next()
                    .and_then(|expr| self.base_call_name(expr))
                    .is_some_and(|name| {
                        ASSERTION_PREFIXES
                            .iter()
                            .any(|prefix| name.starts_with(prefix))
                            || ASSERTION_NAMES.contains(&name)
                    });
                if assertion {
                    StatementKind::Assertion
                } else {
                    StatementKind::Other
                }
            }

            _ => StatementKind::Other,
        }
    }

    fn base_call_name(&self, expr: &Node) -> Option<&'a str> {
        let mut current = expr;
        let mut name = None;

        loop {
            match current.kind {
                NodeKind::MethodCall => {
                    name = current
                        .children
                        .iter()
                        .filter_map(|child| match child {
                            Child::Token(token) if self.lexed.text(*token) != "." => Some(*token),
                            _ => None,
                        })
                        .next_back()
                        .map(|token| self.lexed.text(token));
                    match current.children.first() {
                        Some(Child::Node(receiver)) => current = receiver,
                        _ => break,
                    }
                }

                NodeKind::FieldAccess => match current.children.first() {
                    Some(Child::Node(receiver)) => current = receiver,
                    _ => break,
                },
                _ => break,
            }
        }
        name
    }
}

fn separates(above: &Placed, below: &Placed, group: &BTreeSet<String>) -> bool {
    match (above.kind, below.kind) {
        (StatementKind::Binding, StatementKind::Binding) => {
            let subject = above
                .subject
                .as_ref()
                .is_some_and(|name| below.receivers.contains(name));
            let combined = below.reads.intersection(group).count() >= 2;
            subject || combined
        }

        (left, right) => left != right,
    }
}
