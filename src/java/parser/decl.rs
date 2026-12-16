use super::{Children, Parser};
use crate::java::{
    lexer::TokenKind,
    syntax::{Child, Node, NodeKind},
};

pub const MODIFIER_KEYWORDS: &[&str] = &[
    "public",
    "protected",
    "private",
    "abstract",
    "static",
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

impl Parser<'_, '_> {
    fn at_single_modifier(&self) -> bool {
        let keyword = MODIFIER_KEYWORDS.contains(&self.text_at(0))
            && self.kind_at(0) == TokenKind::Keyword
            && !(self.at("synchronized") && self.nth(1, "("));
        let default = self.at("default") && !self.nth(1, ":") && !self.nth(1, "->");
        let sealed = self.at_contextual("sealed")
            && matches!(self.kind_at(1), TokenKind::Ident | TokenKind::Keyword);
        keyword || default || sealed
    }

    pub(super) fn modifiers(&mut self) -> Node {
        let mut children = Vec::new();

        while self.ok() {
            if self.at("@") && !self.nth(1, "interface") {
                children.push(Child::Node(self.annotation()));
            } else if self.at_single_modifier() {
                self.bump(&mut children);
            } else if self.at_contextual("non")
                && self.nth(1, "-")
                && self.text_at(2) == "sealed"
                && self.adjacent(0)
                && self.adjacent(1)
            {
                self.bump_n(3, &mut children);
            } else {
                break;
            }
        }
        Node::new(NodeKind::Modifiers, children)
    }

    pub(super) fn annotation(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);
        self.qualified_name(&mut children);

        if self.at("(") {
            children.push(Child::Node(self.annotation_args()));
        }
        Node::new(NodeKind::Annotation, children)
    }

    fn annotation_args(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);

        let saved = std::mem::replace(&mut self.no_lambda, false);

        while self.ok() && !self.at(")") && !self.at_eof() {
            let before = self.pos;

            if self.at_ident() && self.nth(1, "=") {
                let mut pair = Vec::new();

                self.bump_n(2, &mut pair);
                pair.push(Child::Node(self.element_value()));
                children.push(Child::Node(Node::new(NodeKind::ElementValuePair, pair)));
            } else {
                children.push(Child::Node(self.element_value()));
            }

            if !self.list_comma(")", &mut children) {
                break;
            }

            self.progress_guard(before, "an annotation argument");
        }

        self.no_lambda = saved;
        self.expect(")", &mut children);
        Node::new(NodeKind::AnnotationArgs, children)
    }

    pub(super) fn element_value(&mut self) -> Node {
        if self.at("@") {
            return self.annotation();
        }

        if !self.at("{") {
            return self.expr();
        }

        let mut children = Vec::new();

        self.bump(&mut children);

        while self.ok() && !self.at("}") && !self.at_eof() {
            let before = self.pos;

            children.push(Child::Node(self.element_value()));

            if !self.eat(",", &mut children) {
                break;
            }

            self.progress_guard(before, "an element value");
        }

        self.expect("}", &mut children);
        Node::new(NodeKind::ElementValueArray, children)
    }

    pub(super) fn member(&mut self) -> Node {
        if self.at(";") {
            let mut children = Vec::new();

            self.bump(&mut children);
            return Node::new(NodeKind::EmptyMember, children);
        }

        if self.at("{") || (self.at("static") && self.nth(1, "{")) {
            let mut children = Vec::new();

            if self.at("static") {
                self.bump(&mut children);
            }

            children.push(Child::Node(self.block()));
            return Node::new(NodeKind::Initializer, children);
        }

        let modifiers = self.modifiers();
        self.member_after_modifiers(modifiers)
    }

    pub(super) fn at_type_decl(&self) -> bool {
        self.at("class")
            || self.at("interface")
            || self.at("enum")
            || (self.at("@") && self.nth(1, "interface"))
            || self.at_record_decl()
    }

    fn at_record_decl(&self) -> bool {
        self.at_contextual("record") && self.nth_ident(1) && (self.nth(2, "(") || self.nth(2, "<"))
    }

    pub(super) fn member_after_modifiers(&mut self, modifiers: Node) -> Node {
        if !self.enter() {
            return Node::new(NodeKind::Error, vec![Child::Node(modifiers)]);
        }

        let node = self.member_body(modifiers);

        self.leave();
        node
    }

    fn member_body(&mut self, modifiers: Node) -> Node {
        let mut children = vec![Child::Node(modifiers)];

        if self.at("class") {
            return self.class_decl(children);
        }

        if self.at("interface") {
            return self.interface_decl(children);
        }

        if self.at("enum") {
            return self.enum_decl(children);
        }

        if self.at("@") && self.nth(1, "interface") {
            self.bump_n(2, &mut children);
            self.expect_ident(&mut children);
            children.push(Child::Node(self.class_body()));
            return Node::new(NodeKind::AnnotationDecl, children);
        }

        if self.at_record_decl() {
            return self.record_decl(children);
        }

        if self.at("<") {
            children.push(Child::Node(self.type_params()));
        }

        if self.at_ident() && self.nth(1, "(") {
            self.bump(&mut children);
            children.push(Child::Node(self.params()));

            if self.at("throws") {
                children.push(Child::Node(self.throws_clause()));
            }

            children.push(Child::Node(self.block()));
            return Node::new(NodeKind::ConstructorDecl, children);
        }

        if self.at_ident() && self.nth(1, "{") {
            self.bump(&mut children);
            children.push(Child::Node(self.block()));
            return Node::new(NodeKind::CompactConstructor, children);
        }

        children.push(Child::Node(self.expect_type()));

        if self.at_ident() && self.nth(1, "(") {
            self.bump(&mut children);
            children.push(Child::Node(self.params()));

            if self.at("[") || self.at("@") {
                children.push(Child::Node(self.dims()));
            }

            if self.at("throws") {
                children.push(Child::Node(self.throws_clause()));
            }

            if self.at("{") {
                children.push(Child::Node(self.block()));
            } else {
                if self.at("default") {
                    let mut default = Vec::new();

                    self.bump(&mut default);
                    default.push(Child::Node(self.element_value()));
                    children.push(Child::Node(Node::new(NodeKind::DefaultValue, default)));
                }

                self.expect(";", &mut children);
            }

            return Node::new(NodeKind::MethodDecl, children);
        }

        self.declarators(&mut children);
        self.expect(";", &mut children);
        Node::new(NodeKind::FieldDecl, children)
    }

    pub(super) fn declarators(&mut self, children: &mut Children) {
        loop {
            let before = self.pos;

            children.push(Child::Node(self.declarator()));

            if !self.ok() || !self.eat(",", children) {
                break;
            }

            self.progress_guard(before, "a variable declarator");
        }
    }

    fn declarator(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect_ident(&mut children);

        if self.at("[") || self.at("@") {
            children.push(Child::Node(self.dims()));
        }

        if self.eat("=", &mut children) {
            children.push(Child::Node(self.var_init()));
        }
        Node::new(NodeKind::VarDeclarator, children)
    }

    pub(super) fn var_init(&mut self) -> Node {
        if self.at("{") {
            self.array_init()
        } else {
            self.expr()
        }
    }

    fn class_decl(&mut self, mut children: Children) -> Node {
        self.bump(&mut children);
        self.expect_ident(&mut children);

        if self.at("<") {
            children.push(Child::Node(self.type_params()));
        }

        if self.at("extends") {
            children.push(Child::Node(self.type_list_clause(NodeKind::ExtendsClause)));
        }

        if self.at("implements") {
            children.push(Child::Node(
                self.type_list_clause(NodeKind::ImplementsClause),
            ));
        }

        if self.at_contextual("permits") {
            children.push(Child::Node(self.type_list_clause(NodeKind::PermitsClause)));
        }

        children.push(Child::Node(self.class_body()));
        Node::new(NodeKind::ClassDecl, children)
    }

    fn interface_decl(&mut self, mut children: Children) -> Node {
        self.bump(&mut children);
        self.expect_ident(&mut children);

        if self.at("<") {
            children.push(Child::Node(self.type_params()));
        }

        if self.at("extends") {
            children.push(Child::Node(self.type_list_clause(NodeKind::ExtendsClause)));
        }

        if self.at_contextual("permits") {
            children.push(Child::Node(self.type_list_clause(NodeKind::PermitsClause)));
        }

        children.push(Child::Node(self.class_body()));
        Node::new(NodeKind::InterfaceDecl, children)
    }

    fn record_decl(&mut self, mut children: Children) -> Node {
        self.bump(&mut children);
        self.expect_ident(&mut children);

        if self.at("<") {
            children.push(Child::Node(self.type_params()));
        }

        let mut header = Vec::new();

        self.expect("(", &mut header);

        while self.ok() && !self.at(")") && !self.at_eof() {
            let before = self.pos;
            let mut component = vec![Child::Node(self.modifiers())];

            component.push(Child::Node(self.expect_type()));
            self.varargs(&mut component);
            self.expect_ident(&mut component);
            header.push(Child::Node(Node::new(NodeKind::RecordComponent, component)));

            if !self.list_comma(")", &mut header) {
                break;
            }

            self.progress_guard(before, "a record component");
        }

        self.expect(")", &mut header);
        children.push(Child::Node(Node::new(NodeKind::RecordHeader, header)));

        if self.at("implements") {
            children.push(Child::Node(
                self.type_list_clause(NodeKind::ImplementsClause),
            ));
        }

        children.push(Child::Node(self.class_body()));
        Node::new(NodeKind::RecordDecl, children)
    }

    fn enum_decl(&mut self, mut children: Children) -> Node {
        self.bump(&mut children);
        self.expect_ident(&mut children);

        if self.at("implements") {
            children.push(Child::Node(
                self.type_list_clause(NodeKind::ImplementsClause),
            ));
        }

        let mut body = Vec::new();

        self.expect("{", &mut body);

        while self.ok() && (self.at_ident() || self.at("@")) {
            let before = self.pos;
            let mut constant = vec![Child::Node(self.modifiers())];

            self.expect_ident(&mut constant);

            if self.at("(") {
                constant.push(Child::Node(self.args()));
            }

            if self.at("{") {
                constant.push(Child::Node(self.class_body()));
            }

            body.push(Child::Node(Node::new(NodeKind::EnumConstant, constant)));

            if !self.eat(",", &mut body) {
                break;
            }

            self.progress_guard(before, "an enum constant");
        }

        if self.eat(";", &mut body) {
            self.members(&mut body);
        }

        self.expect("}", &mut body);
        children.push(Child::Node(Node::new(NodeKind::EnumBody, body)));
        Node::new(NodeKind::EnumDecl, children)
    }

    pub(super) fn class_body(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect("{", &mut children);
        self.members(&mut children);
        self.expect("}", &mut children);
        Node::new(NodeKind::ClassBody, children)
    }

    fn members(&mut self, children: &mut Children) {
        while self.ok() && !self.at("}") && !self.at_eof() {
            self.item_or_error(children, "a member declaration", Self::member);
        }
    }

    fn type_list_clause(&mut self, kind: NodeKind) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);

        loop {
            children.push(Child::Node(self.expect_type()));

            if !self.ok() || !self.eat(",", &mut children) {
                break;
            }
        }
        Node::new(kind, children)
    }

    pub(super) fn throws_clause(&mut self) -> Node {
        self.type_list_clause(NodeKind::ThrowsClause)
    }

    pub(super) fn type_params(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);

        while self.ok() && !self.at(">") && !self.at_eof() {
            let before = self.pos;
            let mut param = vec![Child::Node(self.modifiers())];

            self.expect_ident(&mut param);

            if self.eat("extends", &mut param) {
                loop {
                    param.push(Child::Node(self.expect_type()));

                    if !self.ok() || !self.eat("&", &mut param) {
                        break;
                    }
                }
            }

            children.push(Child::Node(Node::new(NodeKind::TypeParam, param)));

            if !self.list_comma(">", &mut children) {
                break;
            }

            self.progress_guard(before, "a type parameter");
        }

        self.expect(">", &mut children);
        Node::new(NodeKind::TypeParams, children)
    }

    pub(super) fn params(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect("(", &mut children);

        while self.ok() && !self.at(")") && !self.at_eof() {
            let before = self.pos;

            children.push(Child::Node(self.param()));

            if !self.list_comma(")", &mut children) {
                break;
            }

            self.progress_guard(before, "a parameter");
        }

        self.expect(")", &mut children);
        Node::new(NodeKind::Params, children)
    }

    pub(super) fn param(&mut self) -> Node {
        let mut children = vec![Child::Node(self.modifiers())];

        children.push(Child::Node(self.expect_type()));
        self.varargs(&mut children);

        if self.at("this") {
            self.bump(&mut children);
        } else if self.at_ident() && self.nth(1, ".") && self.nth(2, "this") {
            self.bump_n(3, &mut children);
        } else {
            self.expect_ident(&mut children);

            if self.at("[") || self.at("@") {
                children.push(Child::Node(self.dims()));
            }
        }
        Node::new(NodeKind::Param, children)
    }

    fn varargs(&mut self, children: &mut Children) {
        while self.at("@") {
            children.push(Child::Node(self.annotation()));
        }

        self.eat("...", children);
    }
}
