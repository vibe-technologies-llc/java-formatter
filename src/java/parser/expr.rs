use super::{Children, Parser};
use crate::java::{
    lexer::TokenKind,
    syntax::{Child, Node, NodeKind},
};

const ASSIGN_OPS: &[&str] = &["=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<="];
const UNARY_OPS: &[&str] = &["+", "-", "++", "--", "!", "~"];
const UNARY_LEVEL: usize = 10;
const RELATIONAL_LEVEL: usize = 6;
const SHIFT_LEVEL: usize = 7;

impl Parser<'_, '_> {
    fn greater_run(&self) -> &'static str {
        if !self.at(">") {
            return "";
        }

        let mut count = 1;

        while count < 3 && self.adjacent(count - 1) && self.nth(count, ">") {
            count += 1;
        }

        let assign = self.adjacent(count - 1) && self.nth(count, "=");
        match (count, assign) {
            (1, false) => ">",
            (1, true) => ">=",
            (2, false) => ">>",
            (2, true) => ">>=",
            (3, false) => ">>>",
            _ => ">>>=",
        }
    }

    fn assignment_op(&self) -> usize {
        if ASSIGN_OPS.iter().any(|op| self.at(op)) {
            return 1;
        }
        match self.greater_run() {
            ">>=" => 3,
            ">>>=" => 4,
            _ => 0,
        }
    }

    fn binary_op(&self, level: usize) -> usize {
        let single = |ops: &[&str]| usize::from(ops.iter().any(|op| self.at(op)));
        match level {
            0 => single(&["||"]),
            1 => single(&["&&"]),
            2 => single(&["|"]),
            3 => single(&["^"]),
            4 => single(&["&"]),
            5 => single(&["==", "!="]),
            RELATIONAL_LEVEL => match self.greater_run() {
                ">" => 1,
                ">=" => 2,
                _ => single(&["<", "<="]),
            },
            SHIFT_LEVEL => match self.greater_run() {
                ">>" => 2,
                ">>>" => 3,
                _ => single(&["<<"]),
            },
            8 => single(&["+", "-"]),
            9 => single(&["*", "/", "%"]),
            _ => 0,
        }
    }

    pub(super) fn expr(&mut self) -> Node {
        if !self.enter() {
            return Node::new(NodeKind::Error, Vec::new());
        }

        let node = self.expr_inner();

        self.leave();
        node
    }

    fn expr_inner(&mut self) -> Node {
        if self.at_lambda() {
            return self.lambda();
        }

        let target = self.conditional();
        let op = self.assignment_op();

        if op == 0 || !self.ok() {
            return target;
        }

        let mut children = vec![Child::Node(target)];

        self.bump_n(op, &mut children);
        children.push(Child::Node(self.expr()));
        Node::new(NodeKind::Assign, children)
    }

    pub(super) fn conditional(&mut self) -> Node {
        let condition = self.binary(0);

        if !self.at("?") {
            return condition;
        }

        let mut children = vec![Child::Node(condition)];

        self.bump(&mut children);

        let saved = std::mem::replace(&mut self.no_lambda, false);

        children.push(Child::Node(self.expr()));
        self.no_lambda = saved;
        self.expect(":", &mut children);

        let otherwise = if self.at_lambda() {
            self.lambda()
        } else {
            self.conditional()
        };

        children.push(Child::Node(otherwise));
        Node::new(NodeKind::Conditional, children)
    }

    fn binary(&mut self, level: usize) -> Node {
        if level == UNARY_LEVEL {
            return self.unary();
        }

        let mut children = vec![Child::Node(self.binary(level + 1))];

        loop {
            if !self.ok() {
                break;
            }

            if level == RELATIONAL_LEVEL && self.at("instanceof") {
                let subject = finish_binary(std::mem::take(&mut children));

                children.push(Child::Node(self.instance_of(subject)));
                continue;
            }

            let op = self.binary_op(level);

            if op == 0 {
                break;
            }

            self.bump_n(op, &mut children);
            children.push(Child::Node(self.binary(level + 1)));
        }
        finish_binary(children)
    }

    fn instance_of(&mut self, subject: Node) -> Node {
        let mut children = vec![Child::Node(subject)];

        self.bump(&mut children);

        let pattern = self.speculate(|parser| {
            let pattern = parser.pattern()?;
            (pattern.kind == NodeKind::RecordPattern
                || pattern.child(NodeKind::Type).is_some() && !parser.at("("))
            .then_some(pattern)
        });

        if let Some(pattern) = pattern {
            children.push(Child::Node(pattern));
        } else {
            if self.at("final") {
                self.bump(&mut children);
            }

            children.push(Child::Node(self.expect_type()));
        }
        Node::new(NodeKind::InstanceOf, children)
    }

    pub(super) fn pattern(&mut self) -> Option<Node> {
        if self.at_contextual("_") && !self.nth_ident(1) && !self.nth(1, ".") {
            let mut children = Vec::new();

            self.bump(&mut children);
            return Some(Node::new(NodeKind::TypePattern, children));
        }

        let modifiers = self.modifiers();
        let ty = self.ty()?;

        if self.at("(") {
            let mut children = Vec::new();

            if !modifiers.is_empty() {
                return None;
            }

            children.push(Child::Node(ty));
            self.bump(&mut children);

            while self.ok() && !self.at(")") {
                children.push(Child::Node(self.pattern()?));

                if !self.list_comma(")", &mut children) {
                    break;
                }
            }

            if !self.at(")") {
                return None;
            }

            self.bump(&mut children);
            return Some(Node::new(NodeKind::RecordPattern, children));
        }

        if !self.at_ident() {
            return None;
        }

        let mut children = vec![Child::Node(modifiers), Child::Node(ty)];

        self.bump(&mut children);
        Some(Node::new(NodeKind::TypePattern, children))
    }

    fn unary(&mut self) -> Node {
        if !self.enter() {
            return Node::new(NodeKind::Error, Vec::new());
        }

        let node = self.unary_inner();

        self.leave();
        node
    }

    fn unary_inner(&mut self) -> Node {
        if UNARY_OPS.iter().any(|op| self.at(op)) {
            let mut children = Vec::new();

            self.bump(&mut children);
            children.push(Child::Node(self.unary()));
            return Node::new(NodeKind::Prefix, children);
        }

        if self.at("(")
            && !self.at_lambda()
            && let Some(head) = self.cast_head()
        {
            let mut children = head;

            children.push(Child::Node(self.unary()));
            return Node::new(NodeKind::Cast, children);
        }

        let mut node = self.primary();

        while self.ok() && (self.at("++") || self.at("--")) {
            let mut children = vec![Child::Node(node)];

            self.bump(&mut children);
            node = Node::new(NodeKind::Postfix, children);
        }
        node
    }

    fn cast_head(&mut self) -> Option<Children> {
        self.speculate(|parser| {
            let mut children = Vec::new();

            parser.bump(&mut children);

            let ty = parser.ty()?;
            let primitive = ty.child(NodeKind::Dims).is_none()
                && ty
                    .first_token()
                    .is_some_and(|token| parser.lexed.kind(token) == TokenKind::Keyword);

            children.push(Child::Node(ty));

            while parser.at("&") {
                parser.bump(&mut children);
                children.push(Child::Node(parser.ty()?));
            }

            if !parser.at(")") {
                return None;
            }

            parser.bump(&mut children);

            let operand = if primitive {
                parser.starts_operand() || UNARY_OPS.iter().any(|op| parser.at(op))
            } else {
                parser.starts_operand() || parser.at("!") || parser.at("~")
            };
            operand.then_some(children)
        })
    }

    fn starts_operand(&self) -> bool {
        matches!(
            self.kind_at(0),
            TokenKind::Ident
                | TokenKind::IntLit
                | TokenKind::FloatLit
                | TokenKind::CharLit
                | TokenKind::StringLit
                | TokenKind::TextBlock
        ) || [
            "(", "this", "super", "new", "switch", "true", "false", "null", "boolean", "byte",
            "char", "short", "int", "long", "float", "double", "void",
        ]
        .iter()
        .any(|word| self.at(word))
    }

    fn at_lambda(&self) -> bool {
        if self.no_lambda || !self.ok() {
            return false;
        }

        if self.at_ident() {
            return self.nth(1, "->");
        }

        if !self.at("(") {
            return false;
        }

        let mut depth = 0usize;
        let mut ahead = 0;
        loop {
            let kind = self.kind_at(ahead);

            if kind == TokenKind::Eof {
                return false;
            }

            match self.text_at(ahead) {
                "(" if kind == TokenKind::Op => depth += 1,

                ")" if kind == TokenKind::Op => {
                    depth -= 1;

                    if depth == 0 {
                        return self.nth(ahead + 1, "->");
                    }
                }

                ";" | "{" | "}" if kind == TokenKind::Op => return false,
                _ => {}
            }

            ahead += 1;
        }
    }

    fn lambda(&mut self) -> Node {
        let mut params = Vec::new();

        if self.at_ident() {
            self.bump(&mut params);
        } else {
            self.bump(&mut params);

            while self.ok() && !self.at(")") && !self.at_eof() {
                let before = self.pos;

                if self.at_ident() && (self.nth(1, ",") || self.nth(1, ")")) {
                    self.bump(&mut params);
                } else {
                    params.push(Child::Node(self.param()));
                }

                if !self.list_comma(")", &mut params) {
                    break;
                }

                self.progress_guard(before, "a lambda parameter");
            }

            self.expect(")", &mut params);
        }

        let mut children = vec![Child::Node(Node::new(NodeKind::LambdaParams, params))];

        self.expect("->", &mut children);

        let saved = std::mem::replace(&mut self.no_lambda, false);
        let body = if self.at("{") {
            self.block()
        } else {
            self.expr()
        };

        self.no_lambda = saved;
        children.push(Child::Node(body));
        Node::new(NodeKind::Lambda, children)
    }

    fn primary(&mut self) -> Node {
        let base = self.primary_base();
        self.selectors(base)
    }

    fn primary_base(&mut self) -> Node {
        let mut children = Vec::new();

        match self.kind_at(0) {
            TokenKind::IntLit
            | TokenKind::FloatLit
            | TokenKind::CharLit
            | TokenKind::StringLit
            | TokenKind::TextBlock
                if self.ok() =>
            {
                self.bump(&mut children);
                return Node::new(NodeKind::Literal, children);
            }

            _ => {}
        }

        if self.at("true") || self.at("false") || self.at("null") {
            self.bump(&mut children);
            return Node::new(NodeKind::Literal, children);
        }

        if self.at("this") {
            self.bump(&mut children);

            if self.at("(") {
                children.push(Child::Node(self.args()));
                return Node::new(NodeKind::MethodCall, children);
            }

            return Node::new(NodeKind::This, children);
        }

        if self.at("super") {
            self.bump(&mut children);

            if self.at("(") {
                children.push(Child::Node(self.args()));
                return Node::new(NodeKind::MethodCall, children);
            }

            return Node::new(NodeKind::Name, children);
        }

        if self.at("new") {
            return self.new_expr(Vec::new());
        }

        if self.at("(") {
            if self.at_lambda() {
                return self.lambda();
            }

            self.paren_expr(&mut children);
            return Node::new(NodeKind::Paren, children);
        }

        if self.at("switch") {
            self.bump(&mut children);
            self.paren_expr(&mut children);
            children.push(Child::Node(self.switch_body()));
            return Node::new(NodeKind::SwitchExpr, children);
        }

        if self.at_primitive() {
            let ty = self.expect_type();

            return self.type_selector(ty);
        }

        if self.at_ident() {
            if self.at_lambda() {
                return self.lambda();
            }

            if self.nth(1, "<")
                && let Some(ty) = self.speculate(|parser| parser.ty().filter(|_| parser.at("::")))
            {
                return self.type_selector(ty);
            }

            self.bump(&mut children);

            if self.at("(") {
                children.push(Child::Node(self.args()));
                return Node::new(NodeKind::MethodCall, children);
            }

            return Node::new(NodeKind::Name, children);
        }

        if self.at("@") {
            let ty = self.expect_type();

            return self.type_selector(ty);
        }

        self.fail("an expression");
        Node::new(NodeKind::Error, children)
    }

    fn type_selector(&mut self, ty: Node) -> Node {
        let mut children = vec![Child::Node(ty)];

        if self.at("::") {
            self.bump(&mut children);

            if self.at("<") {
                self.type_args_or_fail(&mut children);
            }

            if !self.eat("new", &mut children) {
                self.expect_ident(&mut children);
            }

            return Node::new(NodeKind::MethodRef, children);
        }

        self.expect(".", &mut children);
        self.expect("class", &mut children);
        Node::new(NodeKind::ClassLit, children)
    }

    fn type_args_or_fail(&mut self, children: &mut Children) {
        match self.type_args() {
            Some(args) => children.push(Child::Node(args)),
            None => self.fail("type arguments"),
        }
    }

    fn selectors(&mut self, mut node: Node) -> Node {
        while self.ok() {
            if self.at(".") {
                let mut children = vec![Child::Node(node)];

                self.bump(&mut children);
                if self.at("<") {
                    self.type_args_or_fail(&mut children);
                    self.expect_ident(&mut children);
                    children.push(Child::Node(self.args()));
                    node = Node::new(NodeKind::MethodCall, children);
                } else if self.at("new") {
                    node = self.new_expr(children);
                } else if self.at("super") && self.nth(1, "(") {
                    self.bump(&mut children);
                    children.push(Child::Node(self.args()));
                    node = Node::new(NodeKind::MethodCall, children);
                } else if self.at("this") || self.at("super") {
                    self.bump(&mut children);
                    node = Node::new(NodeKind::FieldAccess, children);
                } else if self.at("class") {
                    self.bump(&mut children);
                    node = Node::new(NodeKind::ClassLit, children);
                } else {
                    self.expect_ident(&mut children);
                    if self.at("(") {
                        children.push(Child::Node(self.args()));
                        node = Node::new(NodeKind::MethodCall, children);
                    } else {
                        node = Node::new(NodeKind::FieldAccess, children);
                    }
                }
            } else if self.at_dims() {
                let mut children = vec![Child::Node(node), Child::Node(self.dims())];
                if self.at("::") {
                    self.bump(&mut children);

                    if !self.eat("new", &mut children) {
                        self.expect_ident(&mut children);
                    }

                    node = Node::new(NodeKind::MethodRef, children);
                } else {
                    self.expect(".", &mut children);
                    self.expect("class", &mut children);
                    node = Node::new(NodeKind::ClassLit, children);
                }
            } else if self.at("[") {
                let mut children = vec![Child::Node(node)];

                self.bump(&mut children);

                let saved = std::mem::replace(&mut self.no_lambda, false);

                children.push(Child::Node(self.expr()));
                self.no_lambda = saved;
                self.expect("]", &mut children);
                node = Node::new(NodeKind::ArrayAccess, children);
            } else if self.at("::") {
                let mut children = vec![Child::Node(node)];

                self.bump(&mut children);

                if self.at("<") {
                    self.type_args_or_fail(&mut children);
                }

                if !self.eat("new", &mut children) {
                    self.expect_ident(&mut children);
                }

                node = Node::new(NodeKind::MethodRef, children);
            } else {
                break;
            }
        }
        node
    }

    fn new_expr(&mut self, mut children: Children) -> Node {
        self.bump(&mut children);

        if self.at("<") {
            self.type_args_or_fail(&mut children);
        }

        if let Some(ty) = self.ty_without_dims() {
            children.push(Child::Node(ty));
        } else {
            self.fail("a type");
            return Node::new(NodeKind::Error, children);
        }

        if self.at("[") || self.at("@") {
            while self.ok() && (self.at("[") || self.at("@")) {
                while self.at("@") {
                    children.push(Child::Node(self.annotation()));
                }

                self.expect("[", &mut children);

                if !self.at("]") {
                    let saved = std::mem::replace(&mut self.no_lambda, false);

                    children.push(Child::Node(self.expr()));
                    self.no_lambda = saved;
                }

                self.expect("]", &mut children);
            }

            if self.at("{") {
                children.push(Child::Node(self.array_init()));
            }

            return Node::new(NodeKind::NewArray, children);
        }

        children.push(Child::Node(self.args()));

        if self.at("{") {
            children.push(Child::Node(self.class_body()));
        }
        Node::new(NodeKind::NewObject, children)
    }

    pub(super) fn args(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect("(", &mut children);

        let saved = std::mem::replace(&mut self.no_lambda, false);

        while self.ok() && !self.at(")") && !self.at_eof() {
            let before = self.pos;

            children.push(Child::Node(self.expr()));

            if !self.list_comma(")", &mut children) {
                break;
            }

            self.progress_guard(before, "an argument");
        }

        self.no_lambda = saved;
        self.expect(")", &mut children);
        Node::new(NodeKind::Args, children)
    }

    pub(super) fn array_init(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);

        let saved = std::mem::replace(&mut self.no_lambda, false);

        while self.ok() && !self.at("}") && !self.at_eof() {
            let before = self.pos;

            children.push(Child::Node(self.var_init()));

            if !self.eat(",", &mut children) {
                break;
            }

            self.progress_guard(before, "an array element");
        }

        self.no_lambda = saved;
        self.expect("}", &mut children);
        Node::new(NodeKind::ArrayInit, children)
    }
}

fn finish_binary(mut children: Children) -> Node {
    if children.len() == 1
        && let Some(Child::Node(node)) = children.pop()
    {
        return node;
    }
    Node::new(NodeKind::Binary, children)
}
