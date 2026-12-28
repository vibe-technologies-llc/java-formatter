use std::collections::HashSet;

use super::{Formatter, Placement, expr::ListEnding};
use crate::{
    doc::Doc,
    java::{
        lexer::TokenKind,
        rewrite::imports::ImportLine,
        syntax::{Child, Node, NodeKind, is_type_decl},
    },
};

const MODIFIER_ORDER: &[&str] = &[
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    "sealed",
    "non-sealed",
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationLayout {
    OwnLine,
    Inline,
    Preserve,
    ByArguments,
}

pub struct ModifierDocs {
    pub lines: Doc,
    pub inline: Doc,
}

impl Formatter<'_> {
    pub fn unit(&self, unit: &Node) -> Doc {
        let mut entries: Vec<(Doc, usize)> = Vec::new();
        let mut previous: Option<&Node> = None;
        let mut imports_done = false;

        for node in unit.nodes() {
            if node.kind == NodeKind::ImportDecl && self.imports.in_place {
                let blank = match previous {
                    None => 0,
                    Some(above) if above.kind == NodeKind::ImportDecl => self
                        .source_blank_lines(node)
                        .min(self.style.max_blank_lines),
                    Some(_) => 1,
                };

                entries.push((self.item(node, |node| self.import_decl(node)), blank));
                previous = Some(node);
                continue;
            }

            if node.kind == NodeKind::ImportDecl {
                if !imports_done {
                    imports_done = true;

                    let block = self.imports_block(unit);

                    if !block.is_nil() {
                        let blank = usize::from(previous.is_some());

                        entries.push((block, blank));
                        previous = Some(node);
                    }
                }

                continue;
            }

            let blank = match previous {
                None => 0,

                Some(above)
                    if matches!(above.kind, NodeKind::PackageDecl | NodeKind::ImportDecl) =>
                {
                    1
                }

                Some(above) => self.member_gap(above, node),
            };

            entries.push((self.item(node, |node| self.declaration(node)), blank));
            previous = Some(node);
        }

        let eof = self.lexed.eof();

        if let Some(comments) = self.final_comments(eof) {
            let blank = if previous.is_some() {
                self.blank_lines_before_token(eof)
                    .min(self.style.max_blank_lines)
            } else {
                0
            };

            entries.push((comments, blank));
        }

        self.items(entries)
    }

    pub fn member_gap(&self, above: &Node, below: &Node) -> usize {
        let source = self.source_blank_lines(below);

        if self.verbatim_span(above).is_some() || self.verbatim_span(below).is_some() {
            return source;
        }

        let field_like =
            |node: &Node| matches!(node.kind, NodeKind::FieldDecl | NodeKind::EmptyMember);
        let bodyless = |node: &Node| {
            node.kind == NodeKind::MethodDecl
                && node.child(NodeKind::Block).is_none()
                && node
                    .last_token()
                    .is_some_and(|token| self.text(token) == ";")
        };
        let grouped =
            self.style.java.keep_bodyless_method_gaps && bodyless(above) && bodyless(below);

        if grouped || field_like(above) && field_like(below) {
            source.min(self.style.max_blank_lines)
        } else {
            self.style.java.blank_lines_between_members
        }
    }

    pub fn declaration(&self, node: &Node) -> Doc {
        match node.kind {
            NodeKind::PackageDecl => self.package_decl(node),
            NodeKind::ModuleDecl => self.module_decl(node),
            NodeKind::ImportDecl => self.import_decl(node),
            kind if is_type_decl(kind) => self.type_decl(node),
            NodeKind::MethodDecl | NodeKind::ConstructorDecl => self.method_decl(node),
            NodeKind::FieldDecl => self.field_decl(node),
            NodeKind::Initializer => self.spaced_children(node),
            NodeKind::CompactConstructor => self.compact_constructor(node),
            NodeKind::EmptyMember => self.tokens_tight(node),
            _ => self.fallback(node),
        }
    }

    fn package_decl(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(modifiers) if modifiers.kind == NodeKind::Modifiers => {
                    let docs = self.modifiers(modifiers, AnnotationLayout::OwnLine, false);

                    parts.push(docs.lines);
                    parts.push(docs.inline);
                }

                Child::Token(token) if self.text(*token) == "package" => {
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(other) => parts.push(self.fallback(other)),
            }
        }
        Doc::concat(parts)
    }

    pub fn import_decl(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for token in node.direct_tokens() {
            parts.push(self.tok(token));

            if matches!(self.text(token), "import" | "static")
                || (self.text(token) == "module" && parts.len() == 3)
            {
                parts.push(Doc::space());
            }
        }
        Doc::concat(parts)
    }

    pub fn imports_block(&self, unit: &Node) -> Doc {
        let imports: Vec<&Node> = unit.children_of(NodeKind::ImportDecl).collect();
        let Some(first) = imports.first() else {
            return Doc::Nil;
        };
        let first_token = first
            .first_token()
            .filter(|_| self.verbatim_span(first).is_none());
        let kept: HashSet<usize> = self
            .imports
            .sections
            .iter()
            .flatten()
            .filter_map(|line| match line {
                ImportLine::Source(token) => Some(*token),
                ImportLine::Added(_) => None,
            })
            .collect();

        let mut header = Vec::new();

        if let Some(token) = first_token.filter(|token| kept.contains(token)) {
            header.extend(self.header_comments(token));
        }

        for removed in imports
            .iter()
            .filter(|import| self.verbatim_span(import).is_none())
        {
            if let Some(token) = removed.first_token().filter(|token| !kept.contains(token))
                && let Some(comments) = self.own_line_comments(token)
            {
                header.push(comments);
            }
        }

        let by_token = |token: usize| {
            imports
                .iter()
                .find(|node| node.first_token() == Some(token))
                .copied()
        };

        let mut sections = Vec::new();

        for section in &self.imports.sections {
            let docs: Vec<Doc> = section
                .iter()
                .filter_map(|line| match line {
                    ImportLine::Source(token) => {
                        by_token(*token).map(|node| self.import_item(node, first_token))
                    }

                    ImportLine::Added(name) => Some(Doc::text(format!("import {name};"))),
                })
                .collect();

            if !docs.is_empty() {
                sections.push(Doc::join(&Doc::hardline(), docs));
            }
        }

        for import in &imports {
            if let Some(token) = import.first_token() {
                self.consumed.borrow_mut().insert(token);
            }
        }

        let blank = Doc::concat([Doc::hardline(), Doc::hardline()]);
        let header_gap = Doc::concat(
            std::iter::once(Doc::hardline())
                .chain((0..self.style.max_blank_lines.min(1)).map(|_| Doc::hardline())),
        );
        let header = (!header.is_empty()).then(|| Doc::join(&header_gap, header));
        let body = (!sections.is_empty()).then(|| Doc::join(&blank, sections));
        match (header, body) {
            (Some(header), Some(body)) => Doc::concat([header, blank, body]),
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => Doc::Nil,
        }
    }

    fn import_item(&self, node: &Node, first_token: Option<usize>) -> Doc {
        if let Some(span) = self.verbatim_span(node) {
            return self.verbatim(span);
        }

        let Some(token) = node.first_token() else {
            return self.import_decl(node);
        };
        let skipped = if Some(token) == first_token {
            self.header_comment_count(token)
        } else {
            0
        };

        let leading = if self.consumed.borrow_mut().insert(token) {
            self.leading_after(token, skipped)
        } else {
            Doc::Nil
        };
        Doc::concat([leading, self.import_decl(node)])
    }

    fn module_decl(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(modifiers) if modifiers.kind == NodeKind::Modifiers => {
                    let docs = self.modifiers(modifiers, AnnotationLayout::OwnLine, false);

                    parts.push(docs.lines);
                    parts.push(docs.inline);
                }

                Child::Node(body) if body.kind == NodeKind::ModuleBody => {
                    parts.push(Doc::space());
                    parts.push(self.module_body(body));
                }

                Child::Token(token) => {
                    let text = self.text(*token);

                    parts.push(self.tok(*token));

                    if matches!(text, "open" | "module") {
                        parts.push(Doc::space());
                    }
                }

                Child::Node(other) => parts.push(self.fallback(other)),
            }
        }
        Doc::concat(parts)
    }

    fn module_body(&self, body: &Node) -> Doc {
        let directives: Vec<&Node> = body.children_of(NodeKind::ModuleDirective).collect();
        let tokens: Vec<usize> = body.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);

        let mut entries = Vec::new();
        let mut previous: Option<&Node> = None;

        for directive in &directives {
            let blank = previous.map_or(0, |_| {
                self.source_blank_lines(directive)
                    .min(self.style.max_blank_lines)
            });

            entries.push((self.item(directive, |node| self.directive(node)), blank));
            previous = Some(directive);
        }
        self.braced(open, self.items(entries), close, !directives.is_empty())
    }

    fn directive(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut previous: Option<(&str, bool)> = None;

        for child in &node.children {
            let (doc, text, word) = match child {
                Child::Token(token) => (
                    self.tok(*token),
                    self.text(*token),
                    matches!(
                        self.lexed.kind(*token),
                        TokenKind::Ident | TokenKind::Keyword
                    ),
                ),
                Child::Node(annotation) => (self.annotation(annotation), "@", false),
            };

            if let Some((before, before_word)) = previous {
                let closes = matches!(text, "," | ";");
                let qualifies = (text == "." && before_word) || (before == "." && word);

                if !closes && !qualifies {
                    parts.push(Doc::space());
                }
            }

            parts.push(doc);
            previous = Some((text, word));
        }
        Doc::concat(parts)
    }

    pub fn type_decl(&self, node: &Node) -> Doc {
        let mut lines = Doc::Nil;
        let mut head = Vec::new();
        let mut clauses = Vec::new();
        let mut body = Doc::Nil;

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        let docs = self.modifiers(inner, AnnotationLayout::OwnLine, false);

                        lines = docs.lines;
                        head.push(docs.inline);
                    }

                    NodeKind::TypeParams => head.push(self.type_params(inner)),

                    NodeKind::RecordHeader => {
                        head.push(self.paren_list(inner, |node| self.record_component(node)));
                    }

                    NodeKind::ExtendsClause
                    | NodeKind::ImplementsClause
                    | NodeKind::PermitsClause => clauses.push(self.type_clause(inner)),

                    NodeKind::ClassBody => {
                        body = self.class_body(inner, self.header_blank_lines(node.kind));
                    }

                    NodeKind::EnumBody => body = self.enum_body(inner),
                    _ => head.push(self.fallback(inner)),
                },

                Child::Token(token) => {
                    let text = self.text(*token);

                    head.push(self.tok(*token));

                    if matches!(text, "class" | "interface" | "enum" | "record") {
                        head.push(Doc::space());
                    }
                }
            }
        }

        let clauses = Doc::concat(
            clauses
                .into_iter()
                .map(|clause| Doc::concat([Doc::line(), clause])),
        );
        let header = Doc::group(Doc::concat([Doc::concat(head), Doc::continuation(clauses)]));
        Doc::concat([lines, header, Doc::space(), body])
    }

    fn type_clause(&self, clause: &Node) -> Doc {
        let mut keyword = Doc::Nil;
        let mut types = Vec::new();
        let mut separators = Vec::new();

        for child in &clause.children {
            match child {
                Child::Token(token) if self.text(*token) == "," => separators.push(*token),
                Child::Token(token) => keyword = self.tok(*token),
                Child::Node(ty) => types.push(self.ty(ty)),
            }
        }

        let fills = match (clause.first_token(), clause.last_token()) {
            (Some(first), Some(last)) => self.fills_list(first, last, &types),
            _ => false,
        };
        let list = if fills {
            self.filled(types, &separators)
        } else {
            self.separated(types, &separators, &Doc::line())
        };

        Doc::group(Doc::concat([keyword, Doc::space(), list]))
    }

    pub fn separated(&self, items: Vec<Doc>, separators: &[usize], line: &Doc) -> Doc {
        let mut parts = Vec::new();

        for (index, item) in items.into_iter().enumerate() {
            if index > 0 {
                if let Some(separator) = separators.get(index - 1) {
                    parts.push(self.tok(*separator));
                }

                parts.push(line.clone());
            }

            parts.push(item);
        }
        Doc::concat(parts)
    }

    fn header_blank_lines(&self, kind: NodeKind) -> usize {
        match kind {
            NodeKind::ClassDecl | NodeKind::InterfaceDecl | NodeKind::RecordDecl => {
                self.style.java.blank_lines_after_class_header
            }

            _ => 0,
        }
    }

    pub fn anonymous_body(&self, body: &Node) -> Doc {
        self.class_body(
            body,
            self.style.java.blank_lines_after_anonymous_class_header,
        )
    }

    fn class_body(&self, body: &Node, header_blank_lines: usize) -> Doc {
        let tokens: Vec<usize> = body.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let members: Vec<&Node> = body.nodes().collect();
        let header_blank_lines = match members.first() {
            Some(first) if self.style.java.keep_class_header_gap => self
                .source_blank_lines(first)
                .min(self.style.max_blank_lines),
            _ => header_blank_lines,
        };
        let contents = self.members(&members);
        self.class_braces(
            open,
            contents,
            close,
            !members.is_empty(),
            header_blank_lines,
        )
    }

    fn members(&self, members: &[&Node]) -> Doc {
        let mut entries = Vec::new();
        let mut previous: Option<&Node> = None;

        for member in members {
            let blank = previous.map_or(0, |above| self.member_gap(above, member));

            entries.push((self.item(member, |node| self.declaration(node)), blank));
            previous = Some(member);
        }
        self.items(entries)
    }

    fn class_braces(
        &self,
        open: usize,
        contents: Doc,
        close: usize,
        has_members: bool,
        header_blank_lines: usize,
    ) -> Doc {
        let java = &self.style.java;
        let dangling = self.own_line_comments(close);

        if !has_members && dangling.is_none() {
            return self.empty_braces(open, close);
        }

        let mut inner = vec![Doc::hardline()];

        if has_members {
            for _ in 0..header_blank_lines {
                inner.push(Doc::hardline());
            }

            inner.push(contents);
        }

        if let Some(comments) = dangling {
            if has_members {
                inner.push(Doc::hardline());

                let blank = self
                    .blank_lines_before_token(close)
                    .min(self.style.max_blank_lines);

                for _ in 0..blank {
                    inner.push(Doc::hardline());
                }
            }

            inner.push(comments);
        }

        if has_members {
            for _ in 0..java.blank_lines_before_class_end {
                inner.push(Doc::hardline());
            }
        }

        Doc::isolate(Doc::concat([
            self.tok(open),
            Doc::indent(Doc::concat(inner)),
            Doc::hardline(),
            self.closing(close),
        ]))
    }

    pub fn braced(&self, open: usize, contents: Doc, close: usize, has_items: bool) -> Doc {
        let dangling = self.own_line_comments(close);

        if !has_items && dangling.is_none() {
            return Doc::isolate(self.empty_braces(open, close));
        }

        let mut inner = vec![Doc::hardline()];

        if has_items {
            inner.push(contents);
        }

        if let Some(comments) = dangling {
            if has_items {
                inner.push(Doc::hardline());

                let blank = self
                    .blank_lines_before_token(close)
                    .min(self.style.max_blank_lines);

                for _ in 0..blank {
                    inner.push(Doc::hardline());
                }
            }

            inner.push(comments);
        }
        Doc::isolate(Doc::concat([
            self.tok(open),
            Doc::indent(Doc::concat(inner)),
            Doc::hardline(),
            self.closing(close),
        ]))
    }

    fn enum_body(&self, body: &Node) -> Doc {
        let tokens: Vec<usize> = body.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);

        let mut constants = Vec::new();
        let mut separators = Vec::new();
        let mut trailing_comma = None;
        let mut semicolon = None;
        let mut members = Vec::new();

        for child in &body.children {
            match child {
                Child::Node(node) if node.kind == NodeKind::EnumConstant => {
                    constants.push(node);
                }

                Child::Node(node) => members.push(node),
                Child::Token(token) if *token == open || *token == close => {}
                Child::Token(token) if self.text(*token) == ";" => semicolon = Some(*token),

                Child::Token(token) => {
                    if semicolon.is_none() {
                        separators.push(*token);
                    }
                }
            }
        }

        if separators.len() == constants.len() && !constants.is_empty() {
            trailing_comma = separators.pop();
        }

        let mut contents = Vec::new();

        if !constants.is_empty() {
            let forced_break = self.one_constant_per_line(&constants);
            let ending = match (semicolon, forced_break) {
                (Some(_), _) => ListEnding::Terminated,
                (None, true) => ListEnding::Breaks,
                (None, false) => ListEnding::MayBreak,
            };
            let detached = self.detach_before_comma(
                trailing_comma,
                ending,
                constants.last().and_then(|constant| constant.last_token()),
            );

            let docs: Vec<Doc> = constants
                .iter()
                .map(|constant| self.enum_constant(constant))
                .collect();
            let line = if forced_break {
                Doc::hardline()
            } else {
                Doc::line()
            };

            let mut list = vec![self.separated(docs, &separators, &line)];

            list.push(self.trailing_comma(trailing_comma, ending, detached));

            if let Some(semi) = semicolon {
                list.push(self.tok(semi));
            }

            contents.push(Doc::group(Doc::concat(list)));
        } else if let Some(semi) = semicolon {
            contents.push(self.tok(semi));
        }

        if !members.is_empty() {
            let gap = self.style.java.blank_lines_between_members;

            if !contents.is_empty() {
                for _ in 0..=gap {
                    contents.push(Doc::hardline());
                }
            }

            contents.push(self.members(&members));
        }

        let has_items = !constants.is_empty() || semicolon.is_some() || !members.is_empty();
        self.class_braces(open, Doc::concat(contents), close, has_items, 0)
    }

    fn one_constant_per_line(&self, constants: &[&Node]) -> bool {
        let complex = constants.iter().any(|constant| {
            constant.nodes().any(|node| match node.kind {
                NodeKind::Args | NodeKind::ClassBody => true,
                NodeKind::Modifiers => !node.is_empty(),
                _ => false,
            })
        });
        let split_in_source = constants
            .iter()
            .skip(1)
            .any(|constant| self.newline_before(constant));
        complex || split_in_source
    }

    pub fn newline_before(&self, node: &Node) -> bool {
        node.first_token()
            .is_some_and(|token| self.newline_before_token(token))
    }

    pub fn newline_before_token(&self, token: usize) -> bool {
        self.lexed
            .leading_trivia(token)
            .iter()
            .any(|trivia| self.lexed.trivia_text(trivia).contains('\n'))
    }

    fn enum_constant(&self, constant: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &constant.children {
            match child {
                Child::Node(node) => match node.kind {
                    NodeKind::Modifiers => {
                        let docs = self.modifiers(node, AnnotationLayout::Preserve, false);

                        parts.push(docs.lines);
                        parts.push(docs.inline);
                    }

                    NodeKind::Args => parts.push(self.args(node)),

                    NodeKind::ClassBody => {
                        parts.push(Doc::space());
                        parts.push(self.anonymous_body(node));
                    }

                    _ => parts.push(self.fallback(node)),
                },
                Child::Token(token) => parts.push(self.tok(*token)),
            }
        }
        Doc::concat(parts)
    }

    fn method_decl(&self, node: &Node) -> Doc {
        let mut lines = Doc::Nil;
        let mut head = Vec::new();
        let mut throws = Doc::Nil;
        let mut tail = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        let docs = self.modifiers(inner, AnnotationLayout::OwnLine, false);

                        lines = docs.lines;
                        head.push(docs.inline);
                    }

                    NodeKind::TypeParams => {
                        head.push(self.type_params(inner));
                        head.push(Doc::space());
                    }

                    NodeKind::Type => {
                        head.push(self.ty(inner));
                        head.push(Doc::space());
                    }

                    NodeKind::Params => head.push(self.params(inner)),
                    NodeKind::Dims => head.push(self.dims(inner)),

                    NodeKind::ThrowsClause => {
                        throws =
                            Doc::continuation(Doc::concat([Doc::line(), self.type_clause(inner)]));
                    }

                    NodeKind::Block => {
                        tail.push(Doc::space());
                        tail.push(self.block(inner));
                    }

                    NodeKind::DefaultValue => {
                        tail.push(Doc::space());
                        tail.push(self.default_value(inner));
                    }

                    _ => head.push(self.fallback(inner)),
                },

                Child::Token(token) => {
                    if self.text(*token) == ";" {
                        tail.push(self.tok(*token));
                    } else {
                        head.push(self.tok(*token));
                    }
                }
            }
        }

        Doc::concat([
            lines,
            Doc::group(Doc::concat([Doc::concat(head), throws])),
            Doc::concat(tail),
        ])
    }

    fn default_value(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Node(value) => parts.push(self.element_value(value)),
            }
        }
        Doc::concat(parts)
    }

    fn compact_constructor(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut lines = Doc::Nil;

        for child in &node.children {
            match child {
                Child::Node(inner) if inner.kind == NodeKind::Modifiers => {
                    let docs = self.modifiers(inner, AnnotationLayout::OwnLine, false);

                    lines = docs.lines;
                    parts.push(docs.inline);
                }

                Child::Node(inner) if inner.kind == NodeKind::Block => {
                    parts.push(Doc::space());
                    parts.push(self.block(inner));
                }

                Child::Node(inner) => parts.push(self.fallback(inner)),
                Child::Token(token) => parts.push(self.tok(*token)),
            }
        }
        Doc::concat([lines, Doc::concat(parts)])
    }

    fn field_decl(&self, node: &Node) -> Doc {
        let mut lines = Doc::Nil;
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        let docs = self.modifiers(inner, AnnotationLayout::Preserve, false);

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
                        parts.push(Doc::space());
                    }
                }
            }
        }
        Doc::concat([lines, Doc::group(Doc::concat(parts))])
    }

    pub fn modifiers(
        &self,
        node: &Node,
        layout: AnnotationLayout,
        add_final: bool,
    ) -> ModifierDocs {
        let mut leading = Vec::new();
        let mut keywords: Vec<Vec<usize>> = Vec::new();
        let mut trailing = Vec::new();

        let mut index = 0;
        let children = &node.children;

        while index < children.len() {
            match &children[index] {
                Child::Node(annotation) => {
                    if keywords.is_empty() {
                        leading.push(annotation);
                    } else {
                        trailing.push(annotation);
                    }
                }

                Child::Token(token) if self.text(*token) == "non" => {
                    let group: Vec<usize> = children[index..]
                        .iter()
                        .take(3)
                        .filter_map(|child| match child {
                            Child::Token(token) => Some(*token),
                            Child::Node(_) => None,
                        })
                        .collect();

                    index += group.len().max(1) - 1;
                    keywords.push(group);
                }

                Child::Token(token) => keywords.push(vec![*token]),
            }

            index += 1;
        }

        let rank = |group: &Vec<usize>| {
            let text: String = group.iter().map(|token| self.text(*token)).collect();
            MODIFIER_ORDER
                .iter()
                .position(|known| *known == text)
                .unwrap_or(MODIFIER_ORDER.len())
        };

        if self.style.java.sort_modifiers {
            keywords.sort_by_key(rank);
        }

        let removed =
            self.removed_modifiers(node, &keywords, !leading.is_empty(), !trailing.is_empty());

        keywords.retain(|group| !removed.contains(&group[0]));

        let first_printed = keywords.first().map(|group| group[0]);
        let hoisted: Vec<usize> = removed
            .iter()
            .copied()
            .chain(first_printed)
            .filter(|token| !self.consumed.borrow().contains(token))
            .collect();
        let comments_above = layout != AnnotationLayout::Inline
            && hoisted
                .iter()
                .any(|token| self.has_own_line_comments(*token));

        let own_line = match layout {
            AnnotationLayout::OwnLine => true,
            AnnotationLayout::Inline => false,

            AnnotationLayout::Preserve => {
                comments_above
                    || leading.last().is_some_and(|annotation| {
                        annotation
                            .last_token()
                            .is_some_and(|last| self.newline_after(last))
                    })
            }

            AnnotationLayout::ByArguments => {
                comments_above || leading.iter().any(|annotation| has_arguments(annotation))
            }
        };

        let leading = self.order_annotations(leading);
        let mut lines = Vec::new();
        let mut inline = Vec::new();

        for annotation in leading {
            if own_line {
                lines.push(self.annotation(annotation));
                lines.push(Doc::hardline());
            } else {
                inline.push(self.annotation(annotation));
                inline.push(Doc::space());
            }
        }

        for token in hoisted {
            let comments = self.leading(token);

            self.consumed.borrow_mut().insert(token);

            if comments_above {
                lines.push(comments);
            } else {
                inline.push(comments);
            }
        }

        inline.extend(removed.iter().map(|token| self.trailing(*token)));

        let mut keyword_docs: Vec<(usize, Doc)> = keywords
            .iter()
            .map(|group| {
                (
                    rank(group),
                    Doc::concat(group.iter().map(|token| self.tok(*token))),
                )
            })
            .collect();

        if add_final && !keywords.iter().any(|group| self.text(group[0]) == "final") {
            let final_rank = MODIFIER_ORDER
                .iter()
                .position(|known| *known == "final")
                .unwrap_or(0);
            let at = keyword_docs
                .iter()
                .position(|(rank, _)| *rank > final_rank)
                .unwrap_or(keyword_docs.len());

            keyword_docs.insert(at, (final_rank, Doc::text("final")));
        }

        for (_, doc) in keyword_docs {
            inline.push(doc);
            inline.push(Doc::space());
            inline.push(Doc::after_line_comment());
        }

        for annotation in trailing {
            inline.push(self.annotation(annotation));
            inline.push(Doc::space());
        }

        ModifierDocs {
            lines: Doc::concat(lines),
            inline: Doc::concat(inline),
        }
    }

    fn removed_modifiers(
        &self,
        node: &Node,
        printed: &[Vec<usize>],
        annotated: bool,
        type_annotated: bool,
    ) -> Vec<usize> {
        let removed: Vec<usize> = printed
            .iter()
            .flatten()
            .copied()
            .filter(|token| self.redundant.contains(token))
            .collect();

        let (Some(first), Some(last)) = (node.first_token(), node.last_token()) else {
            return Vec::new();
        };
        let promotes_annotations = type_annotated
            && printed
                .iter()
                .all(|group| group.iter().all(|token| removed.contains(token)));

        if removed.is_empty() || promotes_annotations {
            return Vec::new();
        }

        let after = last + 1;
        let printed_first = printed.first().map(|group| group[0]).filter(|_| !annotated);

        let commented = (first..=after).any(|token| {
            let mut comments = self.classify(token);

            if token != first && self.trails_to_line_end(token - 1) {
                comments.retain(|comment| comment.placement != Placement::TrailingPrevious);
            }

            if token == first {
                !annotated
                    && comments
                        .iter()
                        .any(|comment| comment.placement == Placement::InlineBefore)
            } else if Some(token) == printed_first {
                comments
                    .iter()
                    .any(|comment| comment.placement != Placement::OwnLine)
            } else {
                !comments.is_empty()
            }
        });
        let (start, end) = (self.lexed.tokens[first].start, self.lexed.tokens[after].end);

        let verbatim = self
            .regions
            .iter()
            .any(|&(region_start, region_end)| region_start < end && region_end > start);

        if commented || verbatim {
            Vec::new()
        } else {
            removed
        }
    }

    pub fn newline_after(&self, token: usize) -> bool {
        let next = token + 1;
        next < self.lexed.tokens.len()
            && self
                .lexed
                .leading_trivia(next)
                .iter()
                .any(|trivia| self.lexed.trivia_text(trivia).contains('\n'))
    }

    pub fn annotation(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(args) => parts.push(self.annotation_args(args)),
            }
        }
        Doc::concat(parts)
    }

    fn annotation_args(&self, node: &Node) -> Doc {
        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);

        if let Some(array) = self.sole_array(node, close) {
            let (close, after) = self.tok_split(close);

            return Doc::concat([self.tok(open), self.element_value(array), close, after]);
        }

        let separators: Vec<usize> = tokens[1..tokens.len() - 1].to_vec();
        let mut values: Vec<Option<Doc>> = node
            .nodes()
            .map(|value| {
                Some(if value.kind == NodeKind::ElementValuePair {
                    self.element_pair(value)
                } else {
                    self.element_value(value)
                })
            })
            .collect();

        let values: Vec<Doc> = match self.element_order(open) {
            Some(order) => order
                .iter()
                .filter_map(|index| values.get_mut(*index).and_then(Option::take))
                .collect(),
            None => values.into_iter().flatten().collect(),
        };
        self.delimited(open, values, &separators, close)
    }

    fn sole_array<'n>(&self, node: &'n Node, close: usize) -> Option<&'n Node> {
        let mut values = node.nodes();

        let array = values
            .next()
            .filter(|value| value.kind == NodeKind::ElementValueArray)?;
        let quiet = |token: usize| self.lexed.comments_before(token).next().is_none();

        (values.next().is_none() && quiet(array.first_token()?) && quiet(close)).then_some(array)
    }

    fn element_pair(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) if self.text(*token) == "=" => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(value) => parts.push(self.element_value(value)),
            }
        }
        Doc::concat(parts)
    }

    pub fn element_value(&self, node: &Node) -> Doc {
        match node.kind {
            NodeKind::Annotation => self.annotation(node),
            NodeKind::ElementValueArray => self.brace_list(node, |value| self.element_value(value)),
            _ => self.expr(node),
        }
    }

    pub fn type_params(&self, node: &Node) -> Doc {
        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let separators = &tokens[1..tokens.len() - 1];
        let params: Vec<Doc> = node.nodes().map(|param| self.type_param(param)).collect();
        Doc::concat([
            self.tok(open),
            self.separated(params, separators, &Doc::space()),
            self.tok(close),
        ])
    }

    fn type_param(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) if inner.kind == NodeKind::Modifiers => {
                    parts.push(
                        self.modifiers(inner, AnnotationLayout::Inline, false)
                            .inline,
                    );
                }

                Child::Node(inner) => parts.push(self.ty(inner)),

                Child::Token(token) => {
                    let text = self.text(*token);
                    if matches!(text, "extends" | "&") {
                        parts.push(Doc::space());
                        parts.push(self.tok(*token));
                        parts.push(Doc::space());
                    } else {
                        parts.push(self.tok(*token));
                    }
                }
            }
        }
        Doc::concat(parts)
    }

    pub fn params(&self, node: &Node) -> Doc {
        self.paren_list(node, |param| self.param(param, false))
    }

    pub fn paren_list(&self, node: &Node, item: impl Fn(&Node) -> Doc) -> Doc {
        if self.style.java.align_parameters {
            return self.aligned_paren_list(node, item);
        }

        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let separators = &tokens[1..tokens.len() - 1];
        let items: Vec<Doc> = node.nodes().map(item).collect();

        if items.is_empty() {
            return Doc::concat([self.tok(open), self.tok(close)]);
        }

        if self.fills_list(open, close, &items) {
            return self.filled_list(open, items, separators, self.tok(close));
        }
        Doc::group(Doc::concat([
            self.tok(open),
            Doc::continuation(Doc::concat([
                Doc::softline(),
                self.separated(items, separators, &Doc::line()),
            ])),
            self.tok(close),
        ]))
    }

    fn aligned_paren_list(&self, node: &Node, item: impl Fn(&Node) -> Doc) -> Doc {
        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let separators = &tokens[1..tokens.len() - 1];
        let items: Vec<Doc> = node.nodes().map(item).collect();

        if items.is_empty() {
            return Doc::concat([self.tok(open), self.tok(close)]);
        }

        if self.fills_list(open, close, &items) {
            return self.aligned_filled_list(open, items, separators, self.tok(close));
        }
        Doc::group(Doc::concat([
            self.tok(open),
            Doc::align(self.separated(items, separators, &Doc::line())),
            self.tok(close),
        ]))
    }

    pub fn param(&self, node: &Node, lambda: bool) -> Doc {
        let add_final = !lambda
            && self.style.java.final_parameters
            && node
                .child(NodeKind::Type)
                .and_then(Node::first_token)
                .is_some_and(|token| self.wants_final(token));
        let mut parts = Vec::new();
        let mut after_type = false;

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::Modifiers => {
                        parts.push(
                            self.modifiers(inner, AnnotationLayout::Inline, add_final)
                                .inline,
                        );
                    }

                    NodeKind::Type => {
                        parts.push(self.ty(inner));
                        after_type = true;
                    }

                    NodeKind::Annotation => {
                        parts.push(Doc::space());
                        parts.push(self.annotation(inner));
                    }

                    NodeKind::Dims => parts.push(self.dims(inner)),
                    _ => parts.push(self.fallback(inner)),
                },

                Child::Token(token) => {
                    let text = self.text(*token);
                    if text == "..." {
                        parts.push(self.tok(*token));
                    } else {
                        if after_type && text != "." {
                            parts.push(Doc::space());
                            after_type = false;
                        }

                        parts.push(self.tok(*token));
                    }
                }
            }
        }
        Doc::concat(parts)
    }

    fn record_component(&self, node: &Node) -> Doc {
        self.param(node, true)
    }

    pub fn declarator(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) if self.text(*token) == "=" => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                }

                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(inner) if inner.kind == NodeKind::Dims => parts.push(self.dims(inner)),
                Child::Node(inner) => parts.push(self.initializer(inner)),
            }
        }
        Doc::concat(parts)
    }

    pub fn initializer(&self, value: &Node) -> Doc {
        let doc = if value.kind == NodeKind::ArrayInit {
            self.brace_list(value, |item| self.expr(item))
        } else {
            self.expr(value)
        };
        Doc::concat([Doc::space(), doc])
    }

    pub fn spaced_children(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for (index, child) in node.children.iter().enumerate() {
            if index > 0 {
                parts.push(Doc::space());
            }

            parts.push(match child {
                Child::Token(token) => self.tok(*token),
                Child::Node(inner) if inner.kind == NodeKind::Block => self.block(inner),
                Child::Node(inner) => self.fallback(inner),
            });
        }
        Doc::concat(parts)
    }

    pub fn tokens_tight(&self, node: &Node) -> Doc {
        Doc::concat(node.tokens().into_iter().map(|token| self.tok(token)))
    }

    pub fn fallback(&self, node: &Node) -> Doc {
        match node.kind {
            NodeKind::Annotation => self.annotation(node),
            NodeKind::Type => self.ty(node),
            NodeKind::Block => self.block(node),
            kind if is_type_decl(kind) => self.type_decl(node),
            _ => self.expr(node),
        }
    }
}

fn has_arguments(annotation: &Node) -> bool {
    annotation
        .nodes()
        .any(|arguments| arguments.nodes().next().is_some())
}
