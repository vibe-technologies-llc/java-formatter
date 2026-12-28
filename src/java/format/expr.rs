use super::{Formatter, Placement, decl::AnnotationLayout};
use crate::{
    config::{ArgumentWrapping, OperatorPosition, TrailingCommas},
    doc::Doc,
    java::{
        lexer::TriviaKind,
        syntax::{Child, Node, NodeKind},
    },
};

const CHAIN_BREAK_MIN_CALLS: usize = 2;

#[derive(Clone, Copy)]
pub enum ListEnding {
    Breaks,
    MayBreak,
    Terminated,
}

enum Link<'a> {
    Member {
        dot: usize,
        type_args: Option<&'a Node>,
        name: usize,
        args: Option<&'a Node>,
    },
    Index(&'a Node),
}

impl Formatter<'_> {
    pub fn expr(&self, node: &Node) -> Doc {
        match node.kind {
            NodeKind::Literal | NodeKind::Name | NodeKind::This => self.tokens_tight(node),
            NodeKind::FieldAccess | NodeKind::MethodCall => self.chain(node),
            NodeKind::Binary => self.binary(node),
            NodeKind::Assign => self.assign(node),
            NodeKind::Conditional => self.conditional(node),
            NodeKind::Lambda => self.lambda(node),
            NodeKind::NewObject => self.new_object(node),
            NodeKind::NewArray => self.new_array(node),
            NodeKind::ArrayInit => self.brace_list(node, |item| self.expr(item)),
            NodeKind::ArrayAccess => self.array_access(node),
            NodeKind::Cast => self.cast(node),
            NodeKind::Prefix => self.prefix(node),

            NodeKind::Postfix | NodeKind::MethodRef | NodeKind::ClassLit => {
                self.tight_children(node)
            }

            NodeKind::InstanceOf => self.instance_of(node),
            NodeKind::Paren => self.paren(node),
            NodeKind::SwitchExpr => self.switch(node),
            NodeKind::TypePattern | NodeKind::RecordPattern => self.pattern(node),
            NodeKind::Type => self.ty(node),
            NodeKind::Annotation => self.annotation(node),
            NodeKind::ElementValueArray => self.element_value(node),
            NodeKind::Args => self.args(node),
            _ => self.spaced_tokens(node),
        }
    }

    fn spaced_tokens(&self, node: &Node) -> Doc {
        Doc::join(
            &Doc::space(),
            node.tokens().into_iter().map(|token| self.tok(token)),
        )
    }

    fn tight_children(&self, node: &Node) -> Doc {
        Doc::concat(node.children.iter().map(|child| match child {
            Child::Token(token) => self.tok(*token),
            Child::Node(inner) => match inner.kind {
                NodeKind::TypeArgs => self.type_args(inner),
                NodeKind::Dims => self.dims(inner),
                _ => self.expr(inner),
            },
        }))
    }

    pub fn ty(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => parts.push(self.tok(*token)),
                Child::Node(inner) => match inner.kind {
                    NodeKind::Annotation => {
                        parts.push(self.annotation(inner));
                        parts.push(Doc::space());
                    }

                    NodeKind::TypeArgs => parts.push(self.type_args(inner)),
                    NodeKind::Dims => parts.push(self.dims(inner)),
                    _ => parts.push(self.fallback(inner)),
                },
            }
        }
        Doc::concat(parts)
    }

    pub fn dims(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => parts.push(self.tok(*token)),

                Child::Node(annotation) => {
                    parts.push(Doc::space());
                    parts.push(self.annotation(annotation));
                    parts.push(Doc::space());
                }
            }
        }
        Doc::concat(parts)
    }

    pub fn type_args(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(self.tok(*token));

                    if self.text(*token) == "," {
                        parts.push(Doc::space());
                    }
                }

                Child::Node(inner) if inner.kind == NodeKind::Wildcard => {
                    parts.push(self.wildcard(inner));
                }

                Child::Node(inner) => parts.push(self.ty(inner)),
            }
        }
        Doc::concat(parts)
    }

    fn wildcard(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) if matches!(self.text(*token), "extends" | "super") => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                    parts.push(Doc::space());
                }

                Child::Token(token) => parts.push(self.tok(*token)),

                Child::Node(inner) if inner.kind == NodeKind::Annotation => {
                    parts.push(self.annotation(inner));
                    parts.push(Doc::space());
                }

                Child::Node(inner) => parts.push(self.ty(inner)),
            }
        }
        Doc::concat(parts)
    }

    pub fn pattern(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut separators = Vec::new();
        let mut inner_patterns = Vec::new();
        let mut open = None;
        let mut close = None;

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

                        if node.kind == NodeKind::TypePattern {
                            parts.push(Doc::space());
                        }
                    }

                    _ => inner_patterns.push(self.pattern(inner)),
                },
                Child::Token(token) => match self.text(*token) {
                    "(" => open = Some(*token),
                    ")" => close = Some(*token),
                    "," => separators.push(*token),
                    _ => parts.push(self.tok(*token)),
                },
            }
        }

        if let (Some(open), Some(close)) = (open, close) {
            parts.push(self.tok(open));
            parts.push(Doc::continuation(Doc::concat([
                Doc::softline(),
                self.separated(inner_patterns, &separators, &Doc::line()),
            ])));
            parts.push(self.tok(close));
            return Doc::group(Doc::concat(parts));
        }
        Doc::concat(parts)
    }

    pub fn args(&self, node: &Node) -> Doc {
        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let separators = &tokens[1..tokens.len() - 1];
        let args: Vec<&Node> = node.nodes().collect();
        let docs: Vec<Doc> = args.iter().map(|arg| self.expr(arg)).collect();

        if docs.is_empty() {
            return Doc::concat([self.tok(open), self.tok(close)]);
        }

        let block_like: Vec<bool> = args.iter().map(|arg| Self::is_block_like(arg)).collect();
        let hug = block_like.iter().filter(|block| **block).count() == 1
            && args
                .iter()
                .zip(&block_like)
                .all(|(arg, block)| *block || !self.expr(arg).contains_hardline())
            && !separators
                .iter()
                .chain([&open, &close])
                .any(|token| self.has_own_line_comments(*token));

        if !hug {
            return if self.fills_list(open, close, &docs) {
                let (close, after) = self.tok_split(close);

                Doc::concat([self.filled_list(open, docs, separators, close), after])
            } else {
                self.delimited_docs(open, docs, separators, close)
            };
        }

        let expanded = self.delimited_docs(open, docs.clone(), separators, close);
        let hugged = Doc::concat([
            self.tok(open),
            self.separated(docs, separators, &Doc::space()),
            self.tok(close),
        ]);
        Doc::choice(hugged, expanded)
    }

    fn is_block_like(node: &Node) -> bool {
        match node.kind {
            NodeKind::Lambda => node
                .nodes()
                .last()
                .is_some_and(|body| body.kind == NodeKind::Block),
            NodeKind::NewObject => node.child(NodeKind::ClassBody).is_some(),
            NodeKind::SwitchExpr => true,
            _ => false,
        }
    }

    pub fn delimited(
        &self,
        open: usize,
        items: Vec<Doc>,
        separators: &[usize],
        close: usize,
    ) -> Doc {
        if items.is_empty() {
            return Doc::concat([self.tok(open), self.tok(close)]);
        }
        self.delimited_docs(open, items, separators, close)
    }

    fn delimited_docs(
        &self,
        open: usize,
        items: Vec<Doc>,
        separators: &[usize],
        close: usize,
    ) -> Doc {
        let (close, after) = self.tok_split(close);
        Doc::concat([
            Doc::group(Doc::concat([
                self.tok(open),
                Doc::continuation(Doc::concat([
                    Doc::softline(),
                    Doc::group(self.separated(items, separators, &Doc::line())),
                ])),
                close,
            ])),
            after,
        ])
    }

    pub fn fills_list(&self, open: usize, close: usize, items: &[Doc]) -> bool {
        self.style.java.argument_wrapping == ArgumentWrapping::Fill
            && (open + 1..=close).all(|token| self.only_floating_comments(token))
            && items
                .iter()
                .all(|item| !item.contains_hardline_outside_suffixes() && !item.forces_break())
    }

    fn only_floating_comments(&self, token: usize) -> bool {
        self.classify(token).iter().all(|comment| {
            comment.placement == Placement::TrailingPrevious
                && comment.trivia.kind == TriviaKind::BlockComment
        })
    }

    pub fn filled_list(
        &self,
        open: usize,
        items: Vec<Doc>,
        separators: &[usize],
        close: Doc,
    ) -> Doc {
        let mut parts = vec![Doc::Nil, Doc::softline()];

        parts.extend(self.fill_parts(items, separators));
        Doc::group(Doc::concat([
            self.tok(open),
            Doc::continuation(Doc::fill(parts)),
            close,
        ]))
    }

    pub fn aligned_filled_list(
        &self,
        open: usize,
        items: Vec<Doc>,
        separators: &[usize],
        close: Doc,
    ) -> Doc {
        Doc::group(Doc::concat([
            self.tok(open),
            Doc::align(Doc::fill(self.fill_parts(items, separators))),
            close,
        ]))
    }

    fn quiet_between(&self, first: usize, last: usize) -> bool {
        (first + 1..=last).all(|token| self.lexed.comments_before(token).next().is_none())
    }

    pub fn brace_list(&self, node: &Node, item: impl Fn(&Node) -> Doc) -> Doc {
        let tokens: Vec<usize> = node.direct_tokens().collect();
        let (open, close) = (tokens[0], tokens[tokens.len() - 1]);
        let mut separators: Vec<usize> = tokens[1..tokens.len() - 1].to_vec();
        let count = node.nodes().count();

        if count == 0 {
            return Doc::concat([self.tok(open), self.bare_with_dangling(close)]);
        }

        let trailing = (separators.len() == count)
            .then(|| separators.pop())
            .flatten();
        let detached = self.detach_before_comma(
            trailing,
            ListEnding::MayBreak,
            node.nodes().last().and_then(Node::last_token),
        );
        let items: Vec<Doc> = node.nodes().map(item).collect();
        let list = if self.fills(node, open, close) {
            self.filled(items, &separators)
        } else {
            self.separated(items, &separators, &Doc::line())
        };

        Doc::group(Doc::concat([
            self.tok(open),
            Doc::indent(Doc::concat([
                Doc::softline(),
                list,
                self.trailing_comma(trailing, ListEnding::MayBreak, detached),
            ])),
            Doc::softline(),
            self.tok(close),
        ]))
    }

    pub fn detach_before_comma(
        &self,
        existing: Option<usize>,
        ending: ListEnding,
        last: Option<usize>,
    ) -> Option<usize> {
        let synthesized = existing.is_none()
            && self.style.java.trailing_commas == TrailingCommas::Add
            && !matches!(ending, ListEnding::Terminated);
        let last = last.filter(|&token| synthesized && self.has_trailing_comments(token))?;

        self.detach_trailing(last);
        Some(last)
    }

    pub fn trailing_comma(
        &self,
        existing: Option<usize>,
        ending: ListEnding,
        detached: Option<usize>,
    ) -> Doc {
        let comma = self.comma(existing, ending);

        match detached {
            Some(token) => Doc::concat([comma, self.reattach_trailing(token)]),
            None => comma,
        }
    }

    fn comma(&self, existing: Option<usize>, ending: ListEnding) -> Doc {
        if let Some(token) = existing
            && (self.style.java.trailing_commas == TrailingCommas::Preserve
                || self.comment_stays_beside(token))
        {
            return self.tok(token);
        }

        let comma = match self.style.java.trailing_commas {
            TrailingCommas::Preserve | TrailingCommas::Remove => Doc::Nil,
            TrailingCommas::Add => match ending {
                ListEnding::Breaks => Doc::text(","),
                ListEnding::MayBreak => Doc::if_break(Doc::text(","), Doc::Nil),
                ListEnding::Terminated => Doc::Nil,
            },
        };
        let floating_comments = existing.map_or(Doc::Nil, |token| self.trailing(token));

        Doc::concat([comma, floating_comments])
    }

    fn comment_stays_beside(&self, comma: usize) -> bool {
        let floats_from =
            |token: usize| !self.has_trailing_comments(token) || self.trails_to_line_end(token);
        let leads_comma = self
            .classify(comma)
            .iter()
            .any(|comment| comment.placement != Placement::TrailingPrevious);

        leads_comma || !floats_from(comma - 1) || !floats_from(comma)
    }

    fn fills(&self, node: &Node, open: usize, close: usize) -> bool {
        let simple = |item: &Node| match item.kind {
            NodeKind::Literal | NodeKind::Name | NodeKind::FieldAccess => true,
            NodeKind::Prefix => item
                .nodes()
                .all(|operand| operand.kind == NodeKind::Literal),
            _ => false,
        };
        self.quiet_between(open, close) && node.nodes().all(simple)
    }

    pub fn filled(&self, items: Vec<Doc>, separators: &[usize]) -> Doc {
        Doc::fill(self.fill_parts(items, separators))
    }

    fn fill_parts(&self, items: Vec<Doc>, separators: &[usize]) -> Vec<Doc> {
        let mut parts = Vec::new();
        let count = items.len();

        for (index, item) in items.into_iter().enumerate() {
            match separators.get(index).filter(|_| index + 1 < count) {
                Some(separator) => {
                    parts.push(Doc::concat([item, self.tok(*separator)]));
                    parts.push(Doc::line());
                }

                None => parts.push(item),
            }
        }
        parts
    }

    fn bare_with_dangling(&self, close: usize) -> Doc {
        match self.own_line_comments(close) {
            Some(comments) => Doc::concat([
                Doc::indent(Doc::concat([Doc::hardline(), comments])),
                Doc::hardline(),
                self.closing(close),
            ]),
            None => self.tok(close),
        }
    }

    fn binary(&self, node: &Node) -> Doc {
        let mut operands = Vec::new();
        let mut operators: Vec<Vec<usize>> = Vec::new();
        let mut pending: Vec<usize> = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => pending.push(*token),

                Child::Node(inner) => {
                    if !pending.is_empty() {
                        operators.push(std::mem::take(&mut pending));
                    }

                    operands.push(self.expr(inner));
                }
            }
        }

        let mut operands = operands.into_iter();

        let Some(first) = operands.next() else {
            return Doc::Nil;
        };
        let mut rest = Vec::new();

        for (operator, operand) in operators.iter().zip(operands) {
            let op = Doc::concat(operator.iter().map(|token| self.tok(*token)));
            match self.style.java.binary_operator_position {
                OperatorPosition::End => {
                    rest.push(Doc::space());
                    rest.push(op);
                    rest.push(Doc::line());
                    rest.push(operand);
                }

                OperatorPosition::Start => {
                    rest.push(Doc::line());
                    rest.push(op);
                    rest.push(Doc::space());
                    rest.push(operand);
                }
            }
        }
        Doc::group(Doc::concat([first, Doc::continuation(Doc::concat(rest))]))
    }

    fn assign(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut seen_target = false;
        let mut operator = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) if !seen_target => {
                    parts.push(self.expr(inner));
                    seen_target = true;
                }

                Child::Token(token) => operator.push(self.tok(*token)),

                Child::Node(inner) => {
                    parts.push(Doc::space());
                    parts.push(Doc::concat(std::mem::take(&mut operator)));
                    parts.push(Doc::space());
                    parts.push(self.expr(inner));
                }
            }
        }
        Doc::concat(parts)
    }

    fn conditional(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut rest = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) if parts.is_empty() => parts.push(self.expr(inner)),
                Child::Node(inner) => rest.push(self.expr(inner)),

                Child::Token(token) => {
                    rest.push(Doc::line());
                    rest.push(self.tok(*token));
                    rest.push(Doc::space());
                }
            }
        }

        parts.push(Doc::continuation(Doc::concat(rest)));
        Doc::group(Doc::concat(parts))
    }

    fn lambda(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Node(inner) => match inner.kind {
                    NodeKind::LambdaParams => parts.push(self.lambda_params(inner)),

                    NodeKind::Block => {
                        parts.push(Doc::space());
                        parts.push(self.block(inner));
                    }

                    _ => {
                        parts.push(Doc::space());
                        parts.push(self.expr(inner));
                    }
                },

                Child::Token(token) => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                }
            }
        }
        Doc::concat(parts)
    }

    fn lambda_params(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(self.tok(*token));

                    if self.text(*token) == "," {
                        parts.push(Doc::space());
                    }
                }

                Child::Node(param) => parts.push(self.param(param, true)),
            }
        }
        Doc::concat(parts)
    }

    fn new_object(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(self.tok(*token));

                    if self.text(*token) == "new" {
                        parts.push(Doc::space());
                    }
                }

                Child::Node(inner) => match inner.kind {
                    NodeKind::TypeArgs => {
                        parts.push(self.type_args(inner));
                        parts.push(Doc::space());
                    }

                    NodeKind::Type => parts.push(self.ty(inner)),
                    NodeKind::Args => parts.push(self.args(inner)),

                    NodeKind::ClassBody => {
                        parts.push(Doc::space());
                        parts.push(self.anonymous_body(inner));
                    }

                    _ => parts.push(self.expr(inner)),
                },
            }
        }
        Doc::concat(parts)
    }

    fn new_array(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(self.tok(*token));

                    if self.text(*token) == "new" {
                        parts.push(Doc::space());
                    }
                }

                Child::Node(inner) => match inner.kind {
                    NodeKind::Type => parts.push(self.ty(inner)),
                    NodeKind::TypeArgs => parts.push(self.type_args(inner)),

                    NodeKind::Annotation => {
                        parts.push(Doc::space());
                        parts.push(self.annotation(inner));
                        parts.push(Doc::space());
                    }

                    NodeKind::ArrayInit => {
                        if self.style.java.space_before_array_initializer {
                            parts.push(Doc::space());
                        }

                        parts.push(self.brace_list(inner, |item| self.expr(item)));
                    }

                    _ => parts.push(self.expr(inner)),
                },
            }
        }
        Doc::concat(parts)
    }

    fn array_access(&self, node: &Node) -> Doc {
        Doc::concat(node.children.iter().map(|child| match child {
            Child::Token(token) => self.tok(*token),
            Child::Node(inner) => self.expr(inner),
        }))
    }

    fn cast(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut closed = false;

        for child in &node.children {
            match child {
                Child::Token(token) => match self.text(*token) {
                    "&" => {
                        parts.push(Doc::space());
                        parts.push(self.tok(*token));
                        parts.push(Doc::space());
                    }

                    ")" if !closed => {
                        parts.push(self.tok(*token));
                        closed = true;
                    }

                    _ => parts.push(self.tok(*token)),
                },

                Child::Node(inner) if closed => {
                    parts.push(Doc::space());
                    parts.push(self.expr(inner));
                }

                Child::Node(inner) => parts.push(self.ty(inner)),
            }
        }
        Doc::concat(parts)
    }

    fn prefix(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();
        let mut operator = "";

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    operator = self.text(*token);
                    parts.push(self.tok(*token));
                }

                Child::Node(inner) => {
                    let first = inner.first_token().map_or("", |token| self.text(token));
                    let clash = (operator.starts_with('+') && first.starts_with('+'))
                        || (operator.starts_with('-') && first.starts_with('-'));

                    if clash {
                        parts.push(Doc::space());
                    }

                    parts.push(self.expr(inner));
                }
            }
        }
        Doc::concat(parts)
    }

    fn instance_of(&self, node: &Node) -> Doc {
        let mut parts = Vec::new();

        for child in &node.children {
            match child {
                Child::Token(token) => {
                    parts.push(Doc::space());
                    parts.push(self.tok(*token));
                }

                Child::Node(inner) if parts.is_empty() => parts.push(self.expr(inner)),

                Child::Node(inner) => {
                    parts.push(Doc::space());
                    parts.push(match inner.kind {
                        NodeKind::Type => self.ty(inner),
                        _ => self.pattern(inner),
                    });
                }
            }
        }
        Doc::concat(parts)
    }

    fn paren(&self, node: &Node) -> Doc {
        Doc::concat(node.children.iter().map(|child| match child {
            Child::Token(token) => self.tok(*token),
            Child::Node(inner) => self.expr(inner),
        }))
    }

    fn chain(&self, node: &Node) -> Doc {
        let mut links = Vec::new();
        let mut current = node;

        loop {
            match current.kind {
                NodeKind::MethodCall | NodeKind::FieldAccess => {
                    let Some(Child::Node(receiver)) = current.children.first() else {
                        break;
                    };
                    let Some(link) = self.member_link(current) else {
                        break;
                    };

                    links.push(link);
                    current = receiver;
                }

                NodeKind::ArrayAccess if !links.is_empty() => {
                    let Some(Child::Node(receiver)) = current.children.first() else {
                        break;
                    };

                    links.push(Link::Index(current));
                    current = receiver;
                }

                _ => break,
            }
        }

        links.reverse();

        if std::ptr::eq(current, node) {
            return self.unqualified(node);
        }

        let base = if matches!(current.kind, NodeKind::MethodCall | NodeKind::FieldAccess) {
            self.unqualified(current)
        } else {
            self.expr(current)
        };

        if let Some(first_break) = self.source_chain_break(&links) {
            return self.kept_chain(base, &links, first_break);
        }

        let calls = links
            .iter()
            .filter(|link| matches!(link, Link::Member { args: Some(_), .. }))
            .count();

        let short_base = current.kind == NodeKind::This
            || current.kind == NodeKind::Name
                && current.first_token().is_some_and(|token| {
                    let text = self.text(token);
                    text.len() <= self.style.indent_width.max(4)
                        || text.starts_with(char::is_uppercase)
                        || text == "super"
                });
        let mut head_len = count_fields(&links);

        if short_base && head_len < links.len() {
            head_len += 1;
        }

        let rest_calls = links[head_len..]
            .iter()
            .filter(|link| matches!(link, Link::Member { args: Some(_), .. }))
            .count();

        let mut head = vec![base];

        for link in &links[..head_len] {
            head.push(self.link(link));
        }

        if calls < CHAIN_BREAK_MIN_CALLS || rest_calls < CHAIN_BREAK_MIN_CALLS {
            for link in &links[head_len..] {
                head.push(self.link(link));
            }

            return Doc::concat(head);
        }

        let mut rest = Vec::new();

        for link in &links[head_len..] {
            if matches!(link, Link::Member { args: Some(_), .. }) {
                rest.push(Doc::softline());
            }

            rest.push(self.link(link));
        }
        Doc::group(Doc::concat([
            Doc::concat(head),
            Doc::continuation(Doc::concat(rest)),
        ]))
    }

    fn source_chain_break(&self, links: &[Link<'_>]) -> Option<usize> {
        if !self.style.java.keep_chain_breaks {
            return None;
        }

        let first_break = links.iter().position(
            |link| matches!(link, Link::Member { dot, .. } if self.newline_before_token(*dot)),
        )?;
        let calls_after = links[first_break..]
            .iter()
            .any(|link| matches!(link, Link::Member { args: Some(_), .. }));

        calls_after.then_some(first_break)
    }

    fn kept_chain(&self, base: Doc, links: &[Link<'_>], first_break: usize) -> Doc {
        let mut head = vec![base];

        for link in &links[..first_break] {
            head.push(self.link(link));
        }

        let mut rest = Vec::new();

        for (index, link) in links[first_break..].iter().enumerate() {
            if index == 0 || matches!(link, Link::Member { args: Some(_), .. }) {
                rest.push(Doc::kept_line());
            }

            rest.push(self.link(link));
        }
        Doc::group(Doc::concat([
            Doc::concat(head),
            Doc::continuation(Doc::concat(rest)),
        ]))
    }

    fn unqualified(&self, node: &Node) -> Doc {
        Doc::concat(node.children.iter().map(|child| match child {
            Child::Token(token) => self.tok(*token),
            Child::Node(inner) => match inner.kind {
                NodeKind::Args => self.args(inner),
                NodeKind::TypeArgs => self.type_args(inner),
                NodeKind::ClassBody => Doc::concat([Doc::space(), self.anonymous_body(inner)]),
                NodeKind::Type => self.ty(inner),
                _ => self.expr(inner),
            },
        }))
    }

    fn member_link<'n>(&self, node: &'n Node) -> Option<Link<'n>> {
        let mut dot = None;
        let mut type_args = None;
        let mut name = None;
        let mut args = None;

        for child in node.children.iter().skip(1) {
            match child {
                Child::Token(token) if self.text(*token) == "." && dot.is_none() => {
                    dot = Some(*token);
                }

                Child::Token(token) => name = Some(*token),
                Child::Node(inner) if inner.kind == NodeKind::TypeArgs => type_args = Some(inner),
                Child::Node(inner) if inner.kind == NodeKind::Args => args = Some(inner),
                Child::Node(_) => return None,
            }
        }
        Some(Link::Member {
            dot: dot?,
            type_args,
            name: name?,
            args,
        })
    }

    fn link(&self, link: &Link<'_>) -> Doc {
        match link {
            Link::Member {
                dot,
                type_args,
                name,
                args,
            } => Doc::concat([
                self.tok(*dot),
                type_args.map_or(Doc::Nil, |args| self.type_args(args)),
                self.tok(*name),
                args.map_or(Doc::Nil, |args| self.args(args)),
            ]),

            Link::Index(node) => {
                let mut parts = Vec::new();

                for child in node.children.iter().skip(1) {
                    parts.push(match child {
                        Child::Token(token) => self.tok(*token),
                        Child::Node(inner) => self.expr(inner),
                    });
                }
                Doc::concat(parts)
            }
        }
    }
}

fn count_fields(links: &[Link<'_>]) -> usize {
    links
        .iter()
        .take_while(|link| !matches!(link, Link::Member { args: Some(_), .. }))
        .count()
}
