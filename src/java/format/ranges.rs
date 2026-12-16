use super::Formatter;
use crate::{
    doc::{Doc, print},
    java::syntax::{Child, Node, NodeKind, is_type_decl},
    lines::LineSet,
};

const JAVA_WHITESPACE: [char; 5] = [' ', '\t', '\n', '\r', '\u{c}'];
const LINE_WHITESPACE: [char; 4] = [' ', '\t', '\r', '\u{c}'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Declaration,
    Import,
    Statement,
    SwitchEntry,
}

#[derive(Clone, Copy)]
struct Item<'n> {
    node: &'n Node,
    depth: usize,
    part: Part,
}

struct Edit {
    start: usize,
    end: usize,
    depth: usize,
    doc: Doc,
    blank_before: bool,
    blank_after: bool,
}

struct LineIndex {
    breaks: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str) -> Self {
        Self {
            breaks: source.match_indices('\n').map(|(at, _)| at).collect(),
        }
    }

    fn line(&self, offset: usize) -> usize {
        self.breaks.partition_point(|&at| at < offset) + 1
    }
}

struct Selection<'f, 'a> {
    formatter: &'f Formatter<'a>,
    lines: &'f LineSet,
    index: LineIndex,
    edits: Vec<Edit>,
}

impl Formatter<'_> {
    pub fn ranges(&self, unit: &Node, lines: &LineSet) -> String {
        let mut selection = Selection {
            formatter: self,
            lines,
            index: LineIndex::new(self.lexed.source),
            edits: Vec::new(),
        };

        selection.unit(unit);
        selection.splice()
    }
}

impl Selection<'_, '_> {
    fn touches(&self, start: usize, end: usize) -> bool {
        let last = end.saturating_sub(1).max(start);

        self.lines
            .overlaps(self.index.line(start), self.index.line(last))
    }

    fn unit(&mut self, unit: &Node) {
        let formatter = self.formatter;
        let in_place = formatter.imports.in_place;

        let imports: Vec<&Node> = unit.children_of(NodeKind::ImportDecl).collect();
        let first = imports.first().and_then(|import| import.first_token());
        let last = imports.last().and_then(|import| import.last_token());

        if !in_place && let (Some(first), Some(last)) = (first, last) {
            let (start, _) = formatter.extended_span(first, first);
            let (_, end) = formatter.extended_span(last, last);

            let declaration_follows = unit
                .nodes()
                .any(|node| node.first_token().is_some_and(|token| token > last));

            if self.touches(start, end) {
                self.edits.push(Edit {
                    start,
                    end,
                    depth: 0,
                    doc: formatter.imports_block(unit),
                    blank_before: true,
                    blank_after: declaration_follows,
                });
            }
        }

        for node in unit.nodes() {
            let part = match node.kind {
                NodeKind::ImportDecl if in_place => Part::Import,
                NodeKind::ImportDecl => continue,
                _ => Part::Declaration,
            };

            self.visit(Item {
                node,
                depth: 0,
                part,
            });
        }
    }

    fn visit(&mut self, item: Item<'_>) {
        let formatter = self.formatter;
        let node = item.node;

        let (Some(first), Some(last)) = (node.first_token(), node.last_token()) else {
            return;
        };

        if formatter.verbatim_span(node).is_some() {
            return;
        }

        let (start, end) = formatter.extended_span(first, last);

        if !self.touches(start, end) {
            return;
        }

        let children = openable(formatter, node, item.depth);

        if children.is_empty() || self.touches_own_lines(node, &children) {
            self.edits.push(Edit {
                start,
                end,
                depth: item.depth,
                doc: format_item(formatter, item),
                blank_before: false,
                blank_after: false,
            });
            return;
        }

        for child in children {
            self.visit(child);
        }
    }

    fn touches_own_lines(&self, node: &Node, children: &[Item<'_>]) -> bool {
        let formatter = self.formatter;
        let tokens = &formatter.lexed.tokens;

        let (Some(first), Some(last)) = (node.first_token(), node.last_token()) else {
            return false;
        };

        let (start, end) = formatter.extended_span(first, last);

        if self.touches(start, tokens[first].start as usize)
            || self.touches(tokens[last].end as usize, end)
        {
            return true;
        }

        let mut skipped = children
            .iter()
            .filter_map(|child| Some((child.node.first_token()?, child.node.last_token()?)))
            .peekable();
        let mut token = first;

        while token <= last {
            if let Some(&(child_first, child_last)) = skipped.peek()
                && token >= child_first
            {
                token = token.max(child_last + 1);
                skipped.next();
                continue;
            }

            if self.touches(tokens[token].start as usize, tokens[token].end as usize) {
                return true;
            }

            token += 1;
        }
        false
    }

    fn splice(mut self) -> String {
        let formatter = self.formatter;
        let source = formatter.lexed.source;

        self.edits.sort_by_key(|edit| edit.start);

        let starts: Vec<usize> = self.edits.iter().map(|edit| edit.start).collect();
        let mut out = String::with_capacity(source.len());
        let mut cursor = 0;

        for (position, edit) in self.edits.into_iter().enumerate() {
            let text = formatter.printed(edit.doc, edit.depth);

            out.push_str(&source[cursor..edit.start]);
            out.truncate(out.trim_end_matches(LINE_WHITESPACE).len());

            let at_line_start = out.is_empty() || out.ends_with('\n');

            cursor = edit.end;

            if text.is_empty() {
                let rest = source[cursor..].trim_start_matches(LINE_WHITESPACE);

                if at_line_start && rest.starts_with('\n') {
                    cursor = source.len() - rest.len() + 1;
                }

                continue;
            }

            if edit.blank_before {
                out.truncate(out.trim_end_matches(JAVA_WHITESPACE).len());

                if !out.is_empty() {
                    out.push_str("\n\n");
                }
            } else if !at_line_start {
                out.push('\n');
            }

            out.push_str(&text);

            let rest = &source[cursor..];
            let next = cursor + (rest.len() - rest.trim_start_matches(JAVA_WHITESPACE).len());

            if next == source.len() {
                continue;
            }

            let same_line = !source[cursor..next].contains('\n');

            if edit.blank_after {
                out.push_str("\n\n");
                cursor = next;
            } else if same_line && starts.get(position + 1) != Some(&next) {
                out.push('\n');
                out.push_str(&formatter.indentation(edit.depth));
                cursor = next;
            }
        }

        out.push_str(&source[cursor..]);
        out
    }
}

impl Formatter<'_> {
    fn printed(&self, doc: Doc, depth: usize) -> String {
        let mut doc = Doc::concat([Doc::hardline(), doc]);

        for _ in 0..depth {
            doc = Doc::indent(doc);
        }

        let printed = print(&doc, &self.print_options());
        let text = printed.trim_end_matches([' ', '\t', '\n']);
        let body = text.strip_prefix('\n').unwrap_or(text);

        if body.trim_start_matches([' ', '\t']).is_empty() {
            String::new()
        } else {
            body.to_owned()
        }
    }

    fn indentation(&self, depth: usize) -> String {
        if self.style.use_tabs {
            "\t".repeat(depth)
        } else {
            " ".repeat(depth * self.style.indent_width)
        }
    }
}

fn format_item(formatter: &Formatter<'_>, item: Item<'_>) -> Doc {
    match item.part {
        Part::Declaration => formatter.item(item.node, |node| formatter.declaration(node)),
        Part::Import => formatter.item(item.node, |node| formatter.import_decl(node)),
        Part::Statement => formatter.item(item.node, |node| formatter.stmt(node)),
        Part::SwitchEntry => formatter.item(item.node, |node| formatter.switch_entry(node)),
    }
}

fn openable<'n>(formatter: &Formatter<'_>, node: &'n Node, depth: usize) -> Vec<Item<'n>> {
    let mut out = Vec::new();

    collect_openable(formatter, node, depth, &mut out);
    out
}

fn collect_openable<'n>(
    formatter: &Formatter<'_>,
    node: &'n Node,
    depth: usize,
    out: &mut Vec<Item<'n>>,
) {
    let inner = depth + 1;

    match node.kind {
        kind if is_type_decl(kind) => {
            for body in node.nodes() {
                let members = body.nodes().filter(|member| match body.kind {
                    NodeKind::ClassBody => true,
                    NodeKind::EnumBody => member.kind != NodeKind::EnumConstant,
                    _ => false,
                });

                push(out, members, inner, Part::Declaration);
            }
        }

        NodeKind::MethodDecl
        | NodeKind::ConstructorDecl
        | NodeKind::CompactConstructor
        | NodeKind::Initializer
        | NodeKind::WhileStmt
        | NodeKind::SyncStmt
        | NodeKind::DoStmt
        | NodeKind::ForStmt
        | NodeKind::ForEachStmt => {
            for block in node.children_of(NodeKind::Block) {
                push(out, block.nodes(), inner, Part::Statement);
            }
        }

        NodeKind::Block => push(out, node.nodes(), inner, Part::Statement),

        NodeKind::IfStmt => {
            let mut after_else = false;

            for child in &node.children {
                match child {
                    Child::Token(token) => after_else = formatter.text(*token) == "else",

                    Child::Node(block) if block.kind == NodeKind::Block => {
                        push(out, block.nodes(), inner, Part::Statement);
                    }

                    Child::Node(chained) if after_else && chained.kind == NodeKind::IfStmt => {
                        collect_openable(formatter, chained, depth, out);
                    }

                    Child::Node(_) => {}
                }
            }
        }

        NodeKind::TryStmt => {
            for child in node.nodes() {
                match child.kind {
                    NodeKind::Block => push(out, child.nodes(), inner, Part::Statement),

                    NodeKind::CatchClause | NodeKind::FinallyClause => {
                        for block in child.children_of(NodeKind::Block) {
                            push(out, block.nodes(), inner, Part::Statement);
                        }
                    }

                    _ => {}
                }
            }
        }

        NodeKind::LocalClass => {
            for declaration in node.nodes() {
                collect_openable(formatter, declaration, depth, out);
            }
        }

        NodeKind::LabeledStmt => push(out, node.nodes(), depth, Part::Statement),

        NodeKind::SwitchStmt => {
            let entries = depth + usize::from(formatter.style.java.indent_switch_cases);

            for body in node.children_of(NodeKind::SwitchBody) {
                push(out, body.nodes(), entries, Part::SwitchEntry);
            }
        }

        _ => {}
    }
}

fn push<'n>(
    out: &mut Vec<Item<'n>>,
    nodes: impl Iterator<Item = &'n Node>,
    depth: usize,
    part: Part,
) {
    out.extend(nodes.map(|node| Item { node, depth, part }));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::{
        Context, Style,
        java::format_with,
        lines::{LineRange, LineSet},
    };

    const METHODS: &str = "class A {\n  int  x=1;\n\n  void one() {\n    int a=1;\n    int b=2;\n  }\n\n  void two() { int c=3; }\n}\n";

    fn style(settings: &[(&str, &str)]) -> Style {
        Style::with_settings("test", settings.iter().copied()).expect("valid settings")
    }

    fn by_lines_with(source: &str, style: &Style, ranges: &[(usize, usize)]) -> String {
        let lines = LineSet::new(
            ranges
                .iter()
                .map(|&(start, end)| LineRange::new(start, end).expect("a valid range")),
        );
        let context = Context {
            lines: Some(&lines),
            ..Context::default()
        };

        format_with(source, style, Path::new("A.java"), &context).expect("formats")
    }

    fn by_lines(source: &str, ranges: &[(usize, usize)]) -> String {
        by_lines_with(source, &Style::default(), ranges)
    }

    #[test]
    fn a_line_inside_a_body_formats_only_its_statement() {
        assert_eq!(
            by_lines(METHODS, &[(5, 5)]),
            "class A {\n  int  x=1;\n\n  void one() {\n        int a = 1;\n    int b=2;\n  }\n\n  void two() { int c=3; }\n}\n"
        );
    }

    #[test]
    fn a_header_line_formats_its_whole_member() {
        assert_eq!(
            by_lines(METHODS, &[(4, 4)]),
            "class A {\n  int  x=1;\n\n    void one() {\n        int a = 1;\n        int b = 2;\n    }\n\n  void two() { int c=3; }\n}\n"
        );
        assert_eq!(
            by_lines(METHODS, &[(9, 9)]),
            "class A {\n  int  x=1;\n\n  void one() {\n    int a=1;\n    int b=2;\n  }\n\n    void two() {\n        int c = 3;\n    }\n}\n"
        );
    }

    #[test]
    fn several_ranges_format_each_touched_item() {
        assert_eq!(
            by_lines(METHODS, &[(2, 2), (6, 6)]),
            "class A {\n    int x = 1;\n\n  void one() {\n    int a=1;\n        int b = 2;\n  }\n\n  void two() { int c=3; }\n}\n"
        );
    }

    #[test]
    fn lines_outside_every_item_change_nothing() {
        assert_eq!(by_lines(METHODS, &[(3, 3), (8, 8), (40, 50)]), METHODS);
    }

    #[test]
    fn the_class_line_formats_the_whole_class() {
        let whole = format_with(
            METHODS,
            &Style::default(),
            Path::new("A.java"),
            &Context::default(),
        )
        .expect("formats");

        assert_eq!(by_lines(METHODS, &[(1, 1)]), whole);
    }

    #[test]
    fn imports_are_sorted_only_when_the_block_is_touched() {
        let source = "import b.B;\nimport a.A;\n\nclass X {\n  A a; B b;\n}\n";

        assert_eq!(
            by_lines(source, &[(5, 5)]),
            "import b.B;\nimport a.A;\n\nclass X {\n    A a;\n    B b;\n}\n"
        );
        assert_eq!(
            by_lines(source, &[(2, 2)]),
            "import a.A;\nimport b.B;\n\nclass X {\n  A a; B b;\n}\n"
        );
    }

    #[test]
    fn rewrites_apply_inside_formatted_items_only() {
        let style = style(&[("java.final-locals", "true"), ("java.add-braces", "true")]);
        let source = "class A {\n    void f() {\n        int a = 1;\n        int b = 2;\n        if (a > b) call(a);\n        if (b > a) call(b);\n    }\n}\n";

        assert_eq!(
            by_lines_with(source, &style, &[(4, 5)]),
            "class A {\n    void f() {\n        int a = 1;\n        final int b = 2;\n        if (a > b) {\n            call(a);\n        }\n        if (b > a) call(b);\n    }\n}\n"
        );
    }

    #[test]
    fn statements_inside_else_if_and_catch_blocks_are_reached() {
        let source = "class A {\n    void f() {\n        if (a) {\n            x();\n        } else if (b) {\n            y( );\n        }\n        try {\n            z();\n        } catch (Exception e) {\n            w( );\n        }\n    }\n}\n";

        assert_eq!(
            by_lines(source, &[(6, 6), (11, 11)]),
            source.replace("y( )", "y()").replace("w( )", "w()")
        );
    }

    #[test]
    fn switch_entries_format_one_at_a_time() {
        let source = "class A {\n    void f() {\n        switch (x) {\n            case 1 ->  a( );\n            case 2 ->  b( );\n        }\n    }\n}\n";

        assert_eq!(
            by_lines(source, &[(5, 5)]),
            "class A {\n    void f() {\n        switch (x) {\n            case 1 ->  a( );\n            case 2 -> b();\n        }\n    }\n}\n"
        );
    }

    #[test]
    fn statements_sharing_a_line_go_on_lines_of_their_own() {
        let source = "class A {\n    void f() {\n        a(); b();\n        c( );\n    }\n}\n";

        assert_eq!(
            by_lines(source, &[(3, 3)]),
            "class A {\n    void f() {\n        a();\n        b();\n        c( );\n    }\n}\n"
        );
    }

    #[test]
    fn an_item_whose_text_ends_its_line_keeps_what_follows_apart() {
        let source = "class A {\n    void f() {\n        a(\n  1); b( );\n    }\n}\n";

        assert_eq!(
            by_lines(source, &[(3, 3)]),
            "class A {\n    void f() {\n        a(1);\n        b( );\n    }\n}\n"
        );
    }

    #[test]
    fn formatter_off_regions_stay_verbatim() {
        let source = "class A {\n    void f() {\n        // @formatter:off\n        a( );\n        // @formatter:on\n        b( );\n    }\n}\n";

        assert_eq!(by_lines(source, &[(4, 6)]), source.replace("b( )", "b()"));
    }

    #[test]
    fn tabs_indent_formatted_items_by_depth() {
        let style = style(&[("use-tabs", "true")]);
        let source = "class A {\n\tvoid f() {\n\t\ta( );\n\t}\n}\n";

        assert_eq!(
            by_lines_with(source, &style, &[(3, 3)]),
            "class A {\n\tvoid f() {\n\t\ta();\n\t}\n}\n"
        );
    }

    #[test]
    fn labeled_statements_open_onto_their_loop() {
        let source = "class A {\n    void f() {\n        outer:\n        for (;;) {\n            a( );\n        }\n    }\n}\n";

        assert_eq!(by_lines(source, &[(5, 5)]), source.replace("a( )", "a()"));
    }
}
