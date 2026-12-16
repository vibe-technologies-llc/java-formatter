use super::Parser;
use crate::java::syntax::{Child, Node, NodeKind};

pub const PRIMITIVES: &[&str] = &[
    "boolean", "byte", "char", "short", "int", "long", "float", "double", "void",
];

impl Parser<'_, '_> {
    pub(super) fn at_primitive(&self) -> bool {
        PRIMITIVES.iter().any(|primitive| self.at(primitive))
    }

    pub(super) fn ty(&mut self) -> Option<Node> {
        self.speculate(|parser| parser.type_inner(true))
    }

    pub(super) fn ty_without_dims(&mut self) -> Option<Node> {
        self.speculate(|parser| parser.type_inner(false))
    }

    pub(super) fn expect_type(&mut self) -> Node {
        self.ty().unwrap_or_else(|| {
            self.fail("a type");
            Node::new(NodeKind::Error, Vec::new())
        })
    }

    fn type_inner(&mut self, with_dims: bool) -> Option<Node> {
        if !self.enter() {
            return None;
        }

        let mut children = Vec::new();

        while self.at("@") && !self.nth(1, "interface") {
            children.push(Child::Node(self.annotation()));
        }

        if self.at_primitive() {
            self.bump(&mut children);
        } else if self.at_ident() {
            self.bump(&mut children);

            if self.at("<") {
                children.push(Child::Node(self.type_args()?));
            }

            while self.at(".") && (self.nth_ident(1) || self.nth(1, "@")) {
                self.bump(&mut children);

                while self.at("@") {
                    children.push(Child::Node(self.annotation()));
                }

                if !self.at_ident() {
                    return None;
                }

                self.bump(&mut children);

                if self.at("<") {
                    children.push(Child::Node(self.type_args()?));
                }
            }
        } else {
            return None;
        }

        if with_dims && self.at_dims() {
            children.push(Child::Node(self.dims()));
        }

        self.leave();
        Some(Node::new(NodeKind::Type, children))
    }

    pub(super) fn at_dims(&self) -> bool {
        let mut ahead = 0;

        while self.nth(ahead, "@") {
            ahead += 2;

            while self.nth(ahead, ".") {
                ahead += 2;
            }

            if self.nth(ahead, "(") {
                return false;
            }
        }
        self.nth(ahead, "[") && self.nth(ahead + 1, "]")
    }

    pub(super) fn dims(&mut self) -> Node {
        let mut children = Vec::new();

        loop {
            while self.at("@") {
                children.push(Child::Node(self.annotation()));
            }
            if self.at("[") && self.nth(1, "]") {
                self.bump_n(2, &mut children);
            } else {
                break;
            }
        }
        Node::new(NodeKind::Dims, children)
    }

    pub(super) fn type_args(&mut self) -> Option<Node> {
        let mut children = Vec::new();

        self.bump(&mut children);

        while self.ok() && !self.at(">") {
            let mut annotations = Vec::new();

            while self.at("@") {
                annotations.push(Child::Node(self.annotation()));
            }

            if self.at("?") {
                let mut wildcard = annotations;

                self.bump(&mut wildcard);

                if self.at("extends") || self.at("super") {
                    self.bump(&mut wildcard);
                    wildcard.push(Child::Node(self.ty()?));
                }

                children.push(Child::Node(Node::new(NodeKind::Wildcard, wildcard)));
            } else {
                let ty = self.ty()?;
                if annotations.is_empty() {
                    children.push(Child::Node(ty));
                } else {
                    annotations.extend(ty.children);
                    children.push(Child::Node(Node::new(NodeKind::Type, annotations)));
                }
            }

            if !self.at(",") {
                break;
            }

            self.bump(&mut children);

            if self.at(">") {
                return None;
            }
        }

        if !self.at(">") {
            return None;
        }

        self.bump(&mut children);
        Some(Node::new(NodeKind::TypeArgs, children))
    }
}
