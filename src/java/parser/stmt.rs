use super::{Children, Parser};
use crate::java::syntax::{Child, Node, NodeKind};

const LOCAL_MODIFIERS: &[&str] = &["final", "abstract", "static", "strictfp"];
const LOCAL_VAR_MODIFIERS: &[&str] = &["final"];
const LOCAL_CLASS_MODIFIER: &str =
    "only `abstract`, `final`, `static` or `strictfp` on a local type";
const LOCAL_VAR_MODIFIER: &str = "only `final` on a local variable";
const ASSIGNMENT_FOLLOWERS: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ".", "[", "++", "--", ";", ">",
    ")", "::", ",",
];

impl Parser<'_, '_> {
    pub(super) fn block(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect("{", &mut children);
        self.statements_until_close(&mut children);
        self.expect("}", &mut children);
        Node::new(NodeKind::Block, children)
    }

    fn statements_until_close(&mut self, children: &mut Children) {
        while self.ok() && !self.at("}") && !self.at_eof() {
            self.item_or_error(children, "a statement", Self::statement);
        }
    }

    pub(super) fn statement(&mut self) -> Node {
        if !self.enter() {
            return Node::new(NodeKind::Error, Vec::new());
        }

        let node = self.statement_inner();

        self.leave();
        node
    }

    fn statement_inner(&mut self) -> Node {
        let mut children = Vec::new();

        match self.text_at(0) {
            "{" if self.at("{") => return self.block(),

            ";" if self.at(";") => {
                self.bump(&mut children);
                return Node::new(NodeKind::EmptyStmt, children);
            }

            "if" if self.at("if") => return self.if_stmt(),

            "while" if self.at("while") => {
                self.bump(&mut children);
                self.paren_expr(&mut children);
                children.push(Child::Node(self.statement()));
                return Node::new(NodeKind::WhileStmt, children);
            }

            "do" if self.at("do") => {
                self.bump(&mut children);
                children.push(Child::Node(self.statement()));
                self.expect("while", &mut children);
                self.paren_expr(&mut children);
                self.expect(";", &mut children);
                return Node::new(NodeKind::DoStmt, children);
            }

            "for" if self.at("for") => return self.for_stmt(),
            "try" if self.at("try") => return self.try_stmt(),

            "switch" if self.at("switch") => {
                self.bump(&mut children);
                self.paren_expr(&mut children);
                children.push(Child::Node(self.switch_body()));
                return Node::new(NodeKind::SwitchStmt, children);
            }

            "return" if self.at("return") => {
                self.bump(&mut children);

                if !self.at(";") {
                    children.push(Child::Node(self.expr()));
                }

                self.expect(";", &mut children);
                return Node::new(NodeKind::ReturnStmt, children);
            }

            "break" | "continue" if self.at("break") || self.at("continue") => {
                let kind = if self.at("break") {
                    NodeKind::BreakStmt
                } else {
                    NodeKind::ContinueStmt
                };

                self.bump(&mut children);

                if self.at_ident() {
                    self.bump(&mut children);
                }

                self.expect(";", &mut children);
                return Node::new(kind, children);
            }

            "throw" if self.at("throw") => {
                self.bump(&mut children);
                children.push(Child::Node(self.expr()));
                self.expect(";", &mut children);
                return Node::new(NodeKind::ThrowStmt, children);
            }

            "synchronized" if self.at("synchronized") && self.nth(1, "(") => {
                self.bump(&mut children);
                self.paren_expr(&mut children);
                children.push(Child::Node(self.block()));
                return Node::new(NodeKind::SyncStmt, children);
            }

            "assert" if self.at("assert") => {
                self.bump(&mut children);
                children.push(Child::Node(self.expr()));

                if self.eat(":", &mut children) {
                    children.push(Child::Node(self.expr()));
                }

                self.expect(";", &mut children);
                return Node::new(NodeKind::AssertStmt, children);
            }

            _ => {}
        }

        if self.at_contextual("yield") && !ASSIGNMENT_FOLLOWERS.contains(&self.text_at(1)) {
            self.bump(&mut children);
            children.push(Child::Node(self.expr()));
            self.expect(";", &mut children);
            return Node::new(NodeKind::YieldStmt, children);
        }

        if self.at_ident() && self.nth(1, ":") {
            self.bump_n(2, &mut children);
            children.push(Child::Node(self.statement()));
            return Node::new(NodeKind::LabeledStmt, children);
        }

        let has_modifiers =
            self.at("@") || LOCAL_MODIFIERS.iter().any(|modifier| self.at(modifier));

        if has_modifiers || self.at_type_decl() {
            let modifiers = self.modifiers();

            if self.at_type_decl() {
                self.restrict_modifiers(&modifiers, LOCAL_MODIFIERS, LOCAL_CLASS_MODIFIER);

                let decl = self.member_after_modifiers(modifiers);

                return Node::new(NodeKind::LocalClass, vec![Child::Node(decl)]);
            }

            self.restrict_modifiers(&modifiers, LOCAL_VAR_MODIFIERS, LOCAL_VAR_MODIFIER);
            return self.local_var(modifiers, true);
        }

        if self.at_local_var() {
            let modifiers = Node::new(NodeKind::Modifiers, Vec::new());

            return self.local_var(modifiers, true);
        }

        children.push(Child::Node(self.expr()));
        self.expect(";", &mut children);
        Node::new(NodeKind::ExprStmt, children)
    }

    fn restrict_modifiers(&mut self, modifiers: &Node, allowed: &[&str], expected: &'static str) {
        let stray = modifiers
            .direct_tokens()
            .find(|token| !allowed.contains(&self.lexed.text(*token)));

        if let Some(token) = stray
            && self.error.is_none()
        {
            self.error = Some(super::ParseError { token, expected });
        }
    }

    pub(super) fn at_local_var(&mut self) -> bool {
        if !(self.at_ident() || self.at_primitive()) {
            return false;
        }
        self.lookahead(|parser| {
            parser.ty()?;

            let declares = parser.at_ident()
                && ["=", ";", ",", "[", ":"]
                    .iter()
                    .any(|follower| parser.nth(1, follower));
            declares.then_some(())
        })
    }

    pub(super) fn local_var(&mut self, modifiers: Node, terminated: bool) -> Node {
        let mut children = vec![Child::Node(modifiers)];

        children.push(Child::Node(self.expect_type()));
        self.declarators(&mut children);

        if terminated {
            self.expect(";", &mut children);
        }
        Node::new(NodeKind::LocalVar, children)
    }

    pub(super) fn paren_expr(&mut self, children: &mut Children) {
        self.expect("(", children);

        let saved = std::mem::replace(&mut self.no_lambda, false);

        children.push(Child::Node(self.expr()));
        self.no_lambda = saved;
        self.expect(")", children);
    }

    fn if_stmt(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);
        self.paren_expr(&mut children);
        children.push(Child::Node(self.statement()));

        if self.eat("else", &mut children) {
            children.push(Child::Node(self.statement()));
        }
        Node::new(NodeKind::IfStmt, children)
    }

    fn for_stmt(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);
        self.expect("(", &mut children);

        let each = self.speculate(|parser| {
            let modifiers = parser.modifiers();
            let ty = parser.ty()?;

            if !(parser.at_ident() && parser.nth(1, ":")) {
                return None;
            }

            let mut head = vec![Child::Node(modifiers), Child::Node(ty)];

            parser.bump_n(2, &mut head);
            Some(head)
        });

        if let Some(head) = each {
            children.extend(head);
            children.push(Child::Node(self.expr()));
            self.expect(")", &mut children);
            children.push(Child::Node(self.statement()));
            return Node::new(NodeKind::ForEachStmt, children);
        }

        if !self.at(";") {
            let mut init = Vec::new();
            let declares = self.at("@") || self.at("final") || self.at_local_var();

            if declares {
                let modifiers = self.modifiers();

                init.push(Child::Node(self.local_var(modifiers, false)));
            } else {
                self.expr_list(&mut init);
            }

            children.push(Child::Node(Node::new(NodeKind::ForInit, init)));
        }

        self.expect(";", &mut children);

        if !self.at(";") {
            children.push(Child::Node(self.expr()));
        }

        self.expect(";", &mut children);

        if !self.at(")") {
            let mut update = Vec::new();

            self.expr_list(&mut update);
            children.push(Child::Node(Node::new(NodeKind::ForUpdate, update)));
        }

        self.expect(")", &mut children);
        children.push(Child::Node(self.statement()));
        Node::new(NodeKind::ForStmt, children)
    }

    fn expr_list(&mut self, children: &mut Children) {
        loop {
            children.push(Child::Node(self.expr()));

            if !self.ok() || !self.eat(",", children) {
                break;
            }
        }
    }

    fn try_stmt(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);

        if self.at("(") {
            let mut resources = Vec::new();

            self.bump(&mut resources);

            while self.ok() && !self.at(")") && !self.at_eof() {
                let before = self.pos;

                resources.push(Child::Node(self.resource()));

                if !self.eat(";", &mut resources) {
                    break;
                }

                self.progress_guard(before, "a resource");
            }

            self.expect(")", &mut resources);
            children.push(Child::Node(Node::new(NodeKind::Resources, resources)));
        }

        children.push(Child::Node(self.block()));

        while self.at("catch") {
            let mut catch = Vec::new();

            self.bump(&mut catch);
            self.expect("(", &mut catch);
            catch.push(Child::Node(self.modifiers()));

            let mut types = Vec::new();

            loop {
                types.push(Child::Node(self.expect_type()));

                if !self.ok() || !self.eat("|", &mut types) {
                    break;
                }
            }

            catch.push(Child::Node(Node::new(NodeKind::CatchType, types)));
            self.expect_ident(&mut catch);
            self.expect(")", &mut catch);
            catch.push(Child::Node(self.block()));
            children.push(Child::Node(Node::new(NodeKind::CatchClause, catch)));
        }

        if self.at("finally") {
            let mut finally = Vec::new();

            self.bump(&mut finally);
            finally.push(Child::Node(self.block()));
            children.push(Child::Node(Node::new(NodeKind::FinallyClause, finally)));
        }

        if children.len() == 2 {
            self.fail("catch or finally");
        }
        Node::new(NodeKind::TryStmt, children)
    }

    fn resource(&mut self) -> Node {
        let declared = self.speculate(|parser| {
            let modifiers = parser.modifiers();
            let ty = parser.ty()?;

            if !(parser.at_ident() && parser.nth(1, "=")) {
                return None;
            }

            let mut children = vec![Child::Node(modifiers), Child::Node(ty)];

            parser.bump_n(2, &mut children);
            Some(children)
        });

        let mut children = declared.unwrap_or_default();

        children.push(Child::Node(self.expr()));
        Node::new(NodeKind::Resource, children)
    }

    pub(super) fn switch_body(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect("{", &mut children);

        while self.ok() && !self.at("}") && !self.at_eof() {
            let before = self.pos;

            children.push(Child::Node(self.switch_entry()));
            self.progress_guard(before, "a switch label");
        }

        self.expect("}", &mut children);
        Node::new(NodeKind::SwitchBody, children)
    }

    fn at_switch_label(&self) -> bool {
        self.at("case") || (self.at("default") && (self.nth(1, ":") || self.nth(1, "->")))
    }

    fn switch_entry(&mut self) -> Node {
        let label = self.switch_label();
        let arrow = label
            .direct_tokens()
            .last()
            .is_some_and(|token| self.lexed.text(token) == "->");
        let mut children = vec![Child::Node(label)];

        if arrow {
            if self.at("{") {
                children.push(Child::Node(self.block()));
            } else if self.at("throw") {
                children.push(Child::Node(self.statement()));
            } else {
                let mut stmt = vec![Child::Node(self.expr())];

                self.expect(";", &mut stmt);
                children.push(Child::Node(Node::new(NodeKind::ExprStmt, stmt)));
            }

            return Node::new(NodeKind::SwitchRule, children);
        }

        while self.ok() && self.at_switch_label() {
            children.push(Child::Node(self.switch_label()));
        }

        while self.ok() && !self.at("}") && !self.at_switch_label() && !self.at_eof() {
            self.item_or_error(&mut children, "a statement", Self::statement);
        }
        Node::new(NodeKind::SwitchGroup, children)
    }

    fn switch_label(&mut self) -> Node {
        let mut children = Vec::new();

        if self.at("default") {
            self.bump(&mut children);
        } else if self.expect("case", &mut children) {
            let saved = std::mem::replace(&mut self.no_lambda, true);

            loop {
                if self.at("default") {
                    self.bump(&mut children);
                } else {
                    children.push(Child::Node(self.case_item()));
                }

                if !self.ok() || !self.eat(",", &mut children) {
                    break;
                }
            }

            if self.at_contextual("when") {
                let mut guard = Vec::new();

                self.bump(&mut guard);
                guard.push(Child::Node(self.expr()));
                children.push(Child::Node(Node::new(NodeKind::Guard, guard)));
            }

            self.no_lambda = saved;
        }

        if !self.eat("->", &mut children) {
            self.expect(":", &mut children);
        }
        Node::new(NodeKind::SwitchLabel, children)
    }

    fn case_item(&mut self) -> Node {
        let pattern = self.speculate(|parser| {
            let pattern = parser.pattern()?;
            let ends =
                [",", "->", ":"].iter().any(|end| parser.at(end)) || parser.at_contextual("when");
            ends.then_some(pattern)
        });
        pattern.unwrap_or_else(|| self.conditional())
    }
}
