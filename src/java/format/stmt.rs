use super::{Formatter, decl::AnnotationLayout};
use crate::{
    config::{LocalAnnotations, UnbracedBody},
    doc::Doc,
    java::{
        rewrite::paragraphs::Paragraphs,
        syntax::{Child, Node, NodeKind},
    },
};

impl Formatter<'_> {
    pub fn block(&self, block: &Node) -> Doc {
        let tokens: Vec<usize> = block.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let statements: Vec<&Node> = block.nodes().collect();
        let contents = self.statements(&statements);
        self.braced(open, contents, close, !statements.is_empty())
    }

    pub fn statements(&self, statements: &[&Node]) -> Doc {
        let mut paragraphs = Paragraphs::new(self.lexed, self.style.java.paragraphs);
        let mut entries = Vec::new();

        for (index, statement) in statements.iter().enumerate() {
            let verbatim = self.verbatim_span(statement).is_some();
            let source = self.source_blank_lines(statement);

            let blank = if index == 0 {
                0
            } else if verbatim || self.verbatim_span(statements[index - 1]).is_some() {
                source
            } else {
                source.min(self.style.max_blank_lines)
            };

            let adjacent = index > 0
                && source == 0
                && !verbatim
                && statement
                    .first_token()
                    .is_some_and(|token| !self.has_own_line_comments(token));
            let separate = paragraphs.next(statement, index > 0 && adjacent, verbatim);
            let blank = if separate && blank == 0 && self.style.max_blank_lines > 0 {
                1
            } else {
                blank
            };

            entries.push((self.item(statement, |node| self.stmt(node)), blank));
        }
        self.items(entries)
    }

    pub fn stmt(&self, node: &Node) -> Doc {
        match node.kind {
            NodeKind::Block => self.block(node),
            NodeKind::LocalVar => self.local_var(node),
            NodeKind::LocalClass => node
                .nodes()
                .next()
                .map_or(Doc::Nil, |decl| self.type_decl(decl)),
            NodeKind::ExprStmt => self.expr_stmt(node),
            NodeKind::IfStmt => self.if_stmt(node),
            NodeKind::WhileStmt | NodeKind::SyncStmt => self.keyword_paren_body(node),
            NodeKind::DoStmt => self.do_stmt(node),
            NodeKind::ForStmt => self.for_stmt(node),
            NodeKind::ForEachStmt => self.for_each(node),
            NodeKind::TryStmt => self.try_stmt(node),
            NodeKind::SwitchStmt => self.switch(node),
            NodeKind::LabeledStmt => self.labeled(node),
            NodeKind::AssertStmt => self.assert_stmt(node),
            NodeKind::ReturnStmt
            | NodeKind::BreakStmt
            | NodeKind::ContinueStmt
            | NodeKind::ThrowStmt
            | NodeKind::YieldStmt => self.simple_stmt(node),
            NodeKind::EmptyStmt => self.tokens_tight(node),
            _ => self.fallback(node),
        }
    }

    pub fn local_var(&self, node: &Node) -> Doc {
        let layout = match self.style.java.local_annotations {
            LocalAnnotations::Preserve => AnnotationLayout::Preserve,
            LocalAnnotations::Inline => AnnotationLayout::Inline,
            LocalAnnotations::ByArguments => AnnotationLayout::ByArguments,
        };

        self.local_var_with(node, layout)
    }

    fn local_var_with(&self, node: &Node, layout: AnnotationLayout) -> Doc {
        let add_final = node
            .child(NodeKind::Type)
            .and_then(Node::first_token)
            .is_some_and(|token| self.wants_final(token));
        let mut lines = Doc::Nil;
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        let docs = self.modifiers(inner, layout, add_final);

                        lines = docs.lines;
                        parts.push(docs.inline);
                    }

                    NodeKind::Type => {
                        parts.push(self.ty(inner));
                        parts.push(Doc::space());
                    }

                    NodeKind::VarDeclarator => parts.push(self.declarator(inner)),
                    _ => parts.push(self.fallback(inner)),
                },

                Child::Token(token) => {
                    parts.push(self.tok(*token));

                    if self.text(*token) == "," {
                        parts.push(Doc::line());
                    }
                }
            }
        }
        Doc::concat([lines, Doc::group(Doc::concat(parts))])
    }

    fn expr_stmt(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) => parts.push(self.expr(inner)),
                Child::Token(token) => parts.push(self.tok(*token)),
            }
        }
        Doc::concat(parts)
    }

    fn simple_stmt(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for (index, child) in node.children.iter().enumerate() {
            match child {
                Child::Token(token) if self.text(*token) == ";" => parts.push(self.tok(*token)),

                Child::Token(token) => {
                    if index > 0 {
                        parts.push(Doc::space());
                    }

                    parts.push(self.tok(*token));
                }

                Child::Node(inner) => {
                    parts.push(Doc::space());
                    parts.push(self.expr(inner));
                }
            }
        }
        Doc::concat(parts)
    }

    fn assert_stmt(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) if self.text(*token) == ":" => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Token(token) if self.text(*token) == "assert" => {
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(inner) => parts.push(self.expr(inner)),
            }
        }
        Doc::concat(parts)
    }

    fn labeled(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => parts.push(self.tok(*token)),

                Child::Node(inner) => {
                    parts.push(Doc::hardline());
                    parts.push(self.item(inner, |node| self.stmt(node)));
                }
            }
        }
        Doc::concat(parts)
    }

    fn paren_head<'n>(&self, node: &'n Node) -> (Doc, Vec<&'n Node>) {
        let mut head = Vec::new();
        let mut after = Doc::Nil;
        let mut rest = Vec::new();
        let mut in_parens = false;
        let mut closed = false;

        for child in &node.children {
            match child {
                Child::Token(token) if !closed => {
                    let text = self.text(*token);
                    match text {
                        "(" => {
                            head.push(Doc::space());
                            head.push(self.tok(*token));
                            in_parens = true;
                        }

                        ")" if in_parens => {
                            let (close, trailing) = self.tok_split(*token);

                            head.push(close);
                            after = trailing;
                            closed = true;
                        }

                        _ => head.push(self.tok(*token)),
                    }
                }

                Child::Node(inner) if in_parens && !closed => head.push(self.expr(inner)),
                Child::Node(inner) => rest.push(inner),
                Child::Token(_) => {}
            }
        }
        (Doc::concat([Doc::group(Doc::concat(head)), after]), rest)
    }

    fn keyword_paren_body(&self, node: &Node) -> Doc {
        let (head, rest) = self.paren_head(node);
        let body = rest.first().map_or(Doc::Nil, |body| self.header_body(body));
        Doc::concat([head, body])
    }

    fn header_body(&self, body: &Node) -> Doc {
        let joinable = self.style.java.unbraced_body == UnbracedBody::SameLine
            && !self.style.java.add_braces
            && !matches!(body.kind, NodeKind::Block | NodeKind::EmptyStmt)
            && !body
                .first_token()
                .is_some_and(|token| token > 0 && self.has_trailing_comments(token - 1));

        if !joinable {
            return self.body(body);
        }

        let detached = body
            .last_token()
            .filter(|&token| self.has_trailing_comments(token));

        if let Some(token) = detached {
            self.detach_trailing(token);
        }

        let item = self.item(body, |node| self.stmt(node));
        let trailing = detached.map_or(Doc::Nil, |token| self.reattach_trailing(token));

        if item.contains_hardline_outside_suffixes() || item.forces_break() {
            return Doc::concat([Doc::indent(Doc::concat([Doc::hardline(), item])), trailing]);
        }
        Doc::concat([
            Doc::group(Doc::indent(Doc::concat([Doc::line(), item]))),
            trailing,
        ])
    }

    pub fn body(&self, body: &Node) -> Doc {
        if body.kind == NodeKind::Block {
            return Doc::concat([Doc::space(), self.block(body)]);
        }

        if body.kind == NodeKind::EmptyStmt && !self.newline_before(body) {
            return self.stmt(body);
        }

        if self.style.java.add_braces {
            return Doc::concat([
                Doc::space(),
                Doc::isolate(Doc::concat([
                    Doc::text("{"),
                    Doc::indent(Doc::concat([
                        Doc::hardline(),
                        self.item(body, |node| self.stmt(node)),
                    ])),
                    Doc::hardline(),
                    Doc::text("}"),
                ])),
            ]);
        }
        Doc::indent(Doc::concat([
            Doc::hardline(),
            self.item(body, |node| self.stmt(node)),
        ]))
    }

    fn if_stmt(&self, node: &Node) -> Doc {
        let (head, rest) = self.paren_head(node);
        let mut parts = vec![head];
        let then = rest[0];

        parts.push(self.header_body(then));

        let else_token = node
            .direct_tokens()
            .find(|token| self.text(*token) == "else");

        if let (Some(else_token), Some(otherwise)) = (else_token, rest.get(1)) {
            let braced_then = then.kind == NodeKind::Block || self.style.java.add_braces;

            if braced_then {
                parts.push(Doc::space());
            } else {
                parts.push(Doc::hardline());
            }

            parts.push(self.tok(else_token));
            if otherwise.kind == NodeKind::IfStmt {
                parts.push(Doc::space());
                parts.push(self.item(otherwise, |node| self.if_stmt(node)));
            } else {
                parts.push(self.header_body(otherwise));
            }
        }
        Doc::concat(parts)
    }

    fn do_stmt(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut seen_body = false;

        for child in &node.children {
            match child {
                Child::Token(token) => match self.text(*token) {
                    "while" => {
                        parts.push(self.tok(*token));
                        parts.push(Doc::space());
                    }

                    _ => parts.push(self.tok(*token)),
                },

                Child::Node(inner) if !seen_body => {
                    seen_body = true;
                    parts.push(self.body(inner));
                    if inner.kind == NodeKind::Block || self.style.java.add_braces {
                        parts.push(Doc::space());
                    } else {
                        parts.push(Doc::hardline());
                    }
                }

                Child::Node(inner) => parts.push(self.expr(inner)),
            }
        }
        Doc::concat(parts)
    }
    fn for_stmt(&self, node: &Node) -> Doc {
        let mut head = Vec::new();
        let mut after = Doc::Nil;
        let mut body = Doc::Nil;
        let mut closed = false;
        let mut after_semicolon = false;

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    if after_semicolon && self.style.java.space_empty_for_clauses {
                        head.push(Doc::space());
                    }

                    match self.text(*token) {
                        "(" if !closed => {
                            head.push(Doc::space());
                            head.push(self.tok(*token));
                        }

                        ")" if !closed => {
                            let (close, trailing) = self.tok_split(*token);

                            head.push(close);
                            after = trailing;
                            closed = true;
                        }

                        _ => head.push(self.tok(*token)),
                    }

                    after_semicolon = self.text(*token) == ";";
                }

                Child::Node(inner) if closed => body = self.header_body(inner),

                Child::Node(inner) => {
                    if after_semicolon {
                        head.push(Doc::line());
                    }

                    head.push(match inner.kind {
                        NodeKind::ForInit | NodeKind::ForUpdate => self.for_clause(inner),
                        _ => self.expr(inner),
                    });
                    after_semicolon = false;
                }
            }
        }
        Doc::concat([
            Doc::group(Doc::continuation(Doc::concat(head))),
            after,
            body,
        ])
    }
    fn for_clause(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) if inner.kind == NodeKind::LocalVar => {
                    parts.push(self.local_var_with(inner, AnnotationLayout::Inline));
                }

                Child::Node(inner) => parts.push(self.expr(inner)),

                Child::Token(token) => {
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }
            }
        }
        Doc::concat(parts)
    }

    fn for_each(&self, node: &Node) -> Doc {
        let add_final = node
            .child(NodeKind::Type)
            .and_then(Node::first_token)
            .is_some_and(|token| self.wants_final(token));
        let mut head = Vec::new();
        let mut after = Doc::Nil;
        let mut body = Doc::Nil;
        let mut closed = false;

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    let text = self.text(*token);
                    match text {
                        "(" if !closed => {
                            head.push(Doc::space());
                            head.push(self.tok(*token));
                        }

                        ":" => {
                            head.push(Doc::space());
                            head.push(self.tok(*token));
                            head.push(Doc::space());
                        }

                        ")" if !closed => {
                            let (close, trailing) = self.tok_split(*token);

                            head.push(close);
                            after = trailing;
                            closed = true;
                        }

                        _ => head.push(self.tok(*token)),
                    }
                }

                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        head.push(
                            self.modifiers(inner, AnnotationLayout::Inline, add_final)
                                .inline,
                        );
                    }

                    NodeKind::Type => {
                        head.push(self.ty(inner));
                        head.push(Doc::space());
                    }

                    _ if closed => body = self.header_body(inner),
                    _ => head.push(self.expr(inner)),
                },
            }
        }
        Doc::concat([Doc::group(Doc::concat(head)), after, body])
    }

    fn try_stmt(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(inner) => match inner.kind {
                    NodeKind::Resources => {
                        parts.push(Doc::space());
                        parts.push(self.resources(inner));
                    }

                    NodeKind::Block => {
                        parts.push(Doc::space());
                        parts.push(self.block(inner));
                    }

                    NodeKind::CatchClause => {
                        parts.push(Doc::space());
                        parts.push(self.catch_clause(inner));
                    }

                    NodeKind::FinallyClause => {
                        parts.push(Doc::space());
                        parts.push(self.spaced_children(inner));
                    }

                    _ => parts.push(self.fallback(inner)),
                },
            }
        }
        Doc::concat(parts)
    }

    fn resources(&self, node: &Node) -> Doc {
        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let separators = &tokens[1..tokens.len() - 1];
        let resources: Vec<Doc> = node
            .nodes()
            .map(|resource| self.resource(resource))
            .collect();

        let trailing = separators.len() == resources.len() && !resources.is_empty();
        let (separators, last) = if trailing {
            (
                &separators[..separators.len() - 1],
                Some(separators[separators.len() - 1]),
            )
        } else {
            (separators, None)
        };
        Doc::group(Doc::concat([
            self.tok(open),
            Doc::continuation(Doc::concat([
                Doc::softline(),
                self.separated(resources, separators, &Doc::line()),
                last.map_or(Doc::Nil, |token| self.tok(token)),
            ])),
            self.tok(close),
        ]))
    }

    fn resource(&self, node: &Node) -> Doc {
        if node.children.len() == 1 {
            return node.nodes().next().map_or(Doc::Nil, |expr| self.expr(expr));
        }

        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        parts.push(
                            self.modifiers(inner, AnnotationLayout::Inline, false)
                                .inline,
                        );
                    }

                    NodeKind::Type => {
                        parts.push(self.ty(inner));
                        parts.push(Doc::space());
                    }

                    _ => {
                        parts.push(Doc::space());
                        parts.push(self.expr(inner));
                    }
                },

                Child::Token(token) if self.text(*token) == "=" => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                }

                Child::Token(token) => parts.push(self.tok(*token)),
            }
        }
        Doc::concat(parts)
    }
    fn catch_clause(&self, node: &Node) -> Doc {
        let add_final = node
            .child(NodeKind::CatchType)
            .and_then(Node::first_token)
            .is_some_and(|token| self.wants_final(token));
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    if !matches!(self.text(*token), "catch" | ")") {
                        parts.push(Doc::space());
                    }

                    parts.push(self.tok(*token));
                }

                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        parts.push(
                            self.modifiers(inner, AnnotationLayout::Inline, add_final)
                                .inline,
                        );
                    }

                    NodeKind::CatchType => parts.push(self.catch_type(inner)),

                    NodeKind::Block => {
                        parts.push(Doc::space());
                        parts.push(self.block(inner));
                    }

                    _ => parts.push(self.fallback(inner)),
                },
            }
        }
        Doc::concat(parts)
    }
    fn catch_type(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(Doc::line());
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Node(inner) => parts.push(self.ty(inner)),
            }
        }
        Doc::group(Doc::continuation(Doc::concat(parts)))
    }

    pub fn switch(&self, node: &Node) -> Doc {
        let (head, rest) = self.paren_head(node);
        let body = rest.first().map_or(Doc::Nil, |body| self.switch_body(body));
        Doc::concat([head, Doc::space(), body])
    }

    fn switch_body(&self, body: &Node) -> Doc {
        let tokens: Vec<usize> = body.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let entries: Vec<&Node> = body.nodes().collect();

        let mut docs = Vec::new();

        for (index, entry) in entries.iter().enumerate() {
            let blank = if index == 0 {
                0
            } else {
                self.source_blank_lines(entry)
                    .min(self.style.max_blank_lines)
            };

            docs.push((self.item(entry, |node| self.switch_entry(node)), blank));
        }

        let contents = self.items(docs);

        if self.style.java.indent_switch_cases || entries.is_empty() {
            return self.braced(open, contents, close, !entries.is_empty());
        }
        Doc::isolate(Doc::concat([
            self.tok(open),
            Doc::hardline(),
            contents,
            Doc::hardline(),
            self.tok(close),
        ]))
    }

    pub fn switch_entry(&self, entry: &Node) -> Doc {
        match entry.kind {
            NodeKind::SwitchRule => self.switch_rule(entry),
            _ => self.switch_group(entry),
        }
    }

    fn switch_label(&self, label: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut items = Vec::new();
        let mut separators = Vec::new();
        let mut keyword = Doc::Nil;
        let mut guard = Doc::Nil;
        let mut terminator = Doc::Nil;

        for child in &label.children {
            match child {
                Child::Token(token) => match self.text(*token) {
                    "case" => keyword = Doc::concat([self.tok(*token), Doc::space()]),

                    "default" if items.is_empty() && separators.is_empty() && keyword.is_nil() => {
                        keyword = self.tok(*token);
                    }

                    "default" => items.push(self.tok(*token)),
                    "," => separators.push(*token),
                    "->" => terminator = Doc::concat([Doc::space(), self.tok(*token)]),
                    _ => terminator = self.tok(*token),
                },

                Child::Node(inner) if inner.kind == NodeKind::Guard => {
                    guard = Doc::concat([Doc::line(), self.spaced_guard(inner)]);
                }

                Child::Node(inner) => items.push(self.case_item(inner)),
            }
        }

        parts.push(keyword);
        parts.push(self.separated(items, &separators, &Doc::line()));
        parts.push(Doc::continuation(guard));
        parts.push(terminator);
        Doc::group(Doc::concat(parts))
    }

    fn spaced_guard(&self, guard: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &guard.children {
            match child {
                Child::Token(token) => {
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Node(inner) => parts.push(self.expr(inner)),
            }
        }
        Doc::concat(parts)
    }

    fn case_item(&self, item: &Node) -> Doc {
        match item.kind {
            NodeKind::TypePattern | NodeKind::RecordPattern => self.pattern(item),
            _ => self.expr(item),
        }
    }

    fn switch_rule(&self, rule: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &rule.children {
            if let Child::Node(inner) = child {
                match inner.kind {
                    NodeKind::SwitchLabel => parts.push(self.switch_label(inner)),

                    NodeKind::Block => {
                        parts.push(Doc::space());
                        parts.push(self.block(inner));
                    }

                    _ => {
                        parts.push(Doc::space());
                        parts.push(self.stmt(inner));
                    }
                }
            }
        }
        Doc::concat(parts)
    }

    fn switch_group(&self, group: &Node) -> Doc {
        let labels: Vec<&Node> = group.children_of(NodeKind::SwitchLabel).collect();
        let statements: Vec<&Node> = group
            .nodes()
            .filter(|node| node.kind != NodeKind::SwitchLabel)
            .collect();

        let mut label_docs = Vec::new();

        for (index, label) in labels.iter().enumerate() {
            label_docs.push(if index == 0 {
                self.switch_label(label)
            } else {
                self.item(label, |node| self.switch_label(node))
            });
        }

        let labels_doc = Doc::join(&Doc::hardline(), label_docs);

        if let [only] = statements.as_slice()
            && only.kind == NodeKind::Block
            && !self.has_own_line_comments(only.first_token().unwrap_or(0))
        {
            return Doc::concat([labels_doc, Doc::space(), self.block(only)]);
        }

        if statements.is_empty() {
            return labels_doc;
        }
        Doc::concat([
            labels_doc,
            Doc::indent(Doc::concat([Doc::hardline(), self.statements(&statements)])),
        ])
    }
}
