use std::rc::Rc;

use unicode_width::UnicodeWidthStr;

use super::{Doc, DocComment, IndentKind, LineKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrintOptions {
    pub max_width: usize,
    pub indent_width: usize,
    pub continuation_width: usize,
    pub use_tabs: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Break,
    Flat,
}

#[derive(Debug, Default)]
struct Indentation {
    text: String,
    width: usize,
    depth: usize,
    parent: Option<Rc<Indentation>>,
}

impl Indentation {
    fn nested(parent: &Rc<Self>, text: String, width: usize) -> Rc<Self> {
        Rc::new(Self {
            text,
            width,
            depth: parent.depth + 1,
            parent: Some(Rc::clone(parent)),
        })
    }

    fn common_ancestor(first: &Rc<Self>, second: &Rc<Self>) -> Rc<Self> {
        let (mut first, mut second) = (first, second);

        while !Rc::ptr_eq(first, second) {
            let (deeper, shallower) = if first.depth >= second.depth {
                (first, second)
            } else {
                (second, first)
            };
            let Some(parent) = deeper.parent.as_ref() else {
                break;
            };

            (first, second) = (parent, shallower);
        }
        Rc::clone(first)
    }
}

#[derive(Clone, Copy)]
enum Task<'a> {
    Doc(&'a Doc),
    Fill(&'a [Doc]),
    Remeasure,
}

#[derive(Clone)]
struct Command<'a> {
    indent: Rc<Indentation>,
    mode: Mode,
    task: Task<'a>,
}

static NIL: Doc = Doc::Nil;

impl<'a> Command<'a> {
    fn new(indent: Rc<Indentation>, mode: Mode, doc: &'a Doc) -> Self {
        Self {
            indent,
            mode,
            task: Task::Doc(doc),
        }
    }

    fn fill(indent: Rc<Indentation>, parts: &'a [Doc]) -> Self {
        Self {
            indent,
            mode: Mode::Break,
            task: Task::Fill(parts),
        }
    }

    fn remeasure(indent: Rc<Indentation>) -> Self {
        Self {
            indent,
            mode: Mode::Break,
            task: Task::Remeasure,
        }
    }

    fn doc(&self) -> &'a Doc {
        match self.task {
            Task::Doc(doc) => doc,
            Task::Fill(_) | Task::Remeasure => &NIL,
        }
    }
}

pub fn print(doc: &Doc, options: &PrintOptions) -> String {
    let root = Rc::new(Indentation::default());
    let mut printer = Printer {
        options,
        out: String::new(),
        column: 0,
        line_start: Rc::clone(&root),
        stack: vec![Command::new(root, Mode::Break, doc)],
        suffixes: Vec::new(),
        remeasure: false,
    };

    printer.run();
    printer.out
}

struct Printer<'a, 'o> {
    options: &'o PrintOptions,
    out: String,
    column: usize,
    line_start: Rc<Indentation>,
    stack: Vec<Command<'a>>,
    suffixes: Vec<Command<'a>>,
    remeasure: bool,
}

impl<'a> Printer<'a, '_> {
    fn run(&mut self) {
        loop {
            let Some(command) = self.stack.pop() else {
                if self.suffixes.is_empty() {
                    break;
                }

                let pending: Vec<_> = self.suffixes.drain(..).rev().collect();

                self.stack.extend(pending);
                continue;
            };

            self.step(command);
        }
    }

    fn step(&mut self, command: Command<'a>) {
        let Command { indent, mode, task } = command;

        let doc = match task {
            Task::Doc(doc) => doc,

            Task::Fill(parts) => {
                self.fill(indent, parts);
                return;
            }

            Task::Remeasure => {
                self.remeasure = true;
                return;
            }
        };

        match doc {
            Doc::Nil | Doc::BreakParent => {}
            Doc::FlushSuffixes => self.flush_suffixes(indent),

            Doc::Text(text) => {
                self.out.push_str(text);
                self.column += text.width();
            }

            Doc::Verbatim(text) => {
                self.out.push_str(text);
                self.column = match text.rfind('\n') {
                    Some(index) => text[index + 1..].width(),
                    None => self.column + text.width(),
                };

                if text.contains('\n') {
                    self.remeasure = true;
                }
            }

            Doc::Concat(parts) => {
                for part in parts.iter().rev() {
                    self.stack.push(Command::new(indent.clone(), mode, part));
                }
            }

            Doc::Indent(kind, inner) => {
                let indent = self.deeper(&indent, *kind);

                self.stack.push(Command::new(indent, mode, inner));
            }

            Doc::Align(inner) => {
                let indent = self.aligned(&indent);

                self.stack.push(Command::new(indent, mode, inner));
            }

            Doc::Isolate(inner) => {
                if mode == Mode::Flat {
                    self.stack.push(Command::remeasure(Rc::clone(&indent)));
                }

                let indent = Indentation::common_ancestor(&indent, &self.line_start);

                self.stack.push(Command::new(indent, Mode::Break, inner));
            }

            Doc::Group { contents, broken } => {
                let chosen = if mode == Mode::Flat && !self.remeasure {
                    if *broken { Mode::Break } else { Mode::Flat }
                } else {
                    self.remeasure = false;

                    let width = self.available();
                    let fits = !*broken && fits(Mode::Flat, &[contents], &self.stack, width);
                    if fits { Mode::Flat } else { Mode::Break }
                };

                self.stack.push(Command::new(indent, chosen, contents));
            }

            Doc::Choice {
                preferred,
                fallback,
            } => {
                let width = self.available();
                let doc =
                    if mode == Mode::Flat || fits(Mode::Flat, &[preferred], &self.stack, width) {
                        preferred
                    } else {
                        fallback
                    };

                self.stack.push(Command::new(indent, Mode::Break, doc));
            }

            Doc::IfBreak { broken, flat } => self.stack.push(Command::new(
                indent,
                mode,
                if mode == Mode::Break { broken } else { flat },
            )),
            Doc::LineSuffix(inner) => self.suffixes.push(Command::new(indent, mode, inner)),

            Doc::Fill(parts) if mode == Mode::Flat => {
                for part in parts.iter().rev() {
                    self.stack
                        .push(Command::new(indent.clone(), Mode::Flat, part));
                }
            }

            Doc::Fill(parts) => self.fill(indent, parts),
            Doc::Line(kind) => self.line(indent, mode, *kind, doc),
            Doc::Comment(comment) => self.comment(&indent, mode, comment),
        }
    }

    fn comment(&mut self, indent: &Rc<Indentation>, mode: Mode, comment: &DocComment) {
        let lines = comment.lines(self.column, indent.width, self.options.max_width);

        for (index, line) in lines.iter().enumerate() {
            if index > 0 {
                self.newline(indent);
            }

            self.out.push_str(line);
            self.column += line.width();
        }

        if lines.len() > 1 && mode == Mode::Flat {
            self.remeasure = true;
        }
    }

    fn fill(&mut self, indent: Rc<Indentation>, parts: &'a [Doc]) {
        let Some((content, rest)) = parts.split_first() else {
            return;
        };
        let width = self.available();
        let Some((separator, after)) = rest.split_first() else {
            let content_mode = if fits(Mode::Flat, &[content], &self.stack, width) {
                Mode::Flat
            } else {
                Mode::Break
            };

            self.stack.push(Command::new(indent, content_mode, content));
            return;
        };

        let content_mode = if fits(Mode::Flat, &[content], &[], width) {
            Mode::Flat
        } else {
            Mode::Break
        };
        let next_fits = content_mode == Mode::Flat
            && !content.contains_line_suffix()
            && match after {
                [next] => {
                    !next.forces_break()
                        && fits(Mode::Flat, &[content, separator, next], &self.stack, width)
                }

                [next, ..] => {
                    !next.forces_break()
                        && flat_width(content) + flat_width(separator) + flat_width(next) <= width
                }

                [] => false,
            };
        let separator_mode = if next_fits { Mode::Flat } else { Mode::Break };

        self.stack.push(Command::fill(indent.clone(), after));
        self.stack
            .push(Command::new(indent.clone(), separator_mode, separator));
        self.stack.push(Command::new(indent, content_mode, content));
    }

    fn flush_suffixes(&mut self, indent: Rc<Indentation>) {
        if self.suffixes.is_empty() {
            return;
        }

        if self
            .suffixes
            .iter()
            .any(|suffix| is_line_comment(suffix.doc()))
        {
            self.line(indent, Mode::Break, LineKind::Fresh, &FRESH_LINE);
            return;
        }

        let spans_lines = self
            .suffixes
            .iter()
            .any(|suffix| suffix.doc().contains_hardline_outside_suffixes());
        let separator = if spans_lines {
            Command::new(indent, Mode::Break, &FRESH_LINE)
        } else {
            Command::new(indent, Mode::Flat, &SPACE_LINE)
        };

        let keeps_space = spans_lines || self.out.ends_with([' ', '\t', '\n']);

        self.trim_trailing_spaces();
        self.stack.push(separator);

        let mut pending: Vec<_> = self.suffixes.drain(..).rev().collect();

        let first = pending.pop();

        self.stack.extend(pending);

        if let Some(first) = first {
            self.push_flushed(first, keeps_space);
        }
    }

    fn push_flushed(&mut self, suffix: Command<'a>, keeps_space: bool) {
        if !keeps_space
            && let Doc::Concat(parts) = suffix.doc()
            && let Some((Doc::Text(space), comment)) = parts.split_first()
            && space == " "
        {
            self.stack.extend(
                comment
                    .iter()
                    .rev()
                    .map(|part| Command::new(suffix.indent.clone(), suffix.mode, part)),
            );
        } else {
            self.stack.push(suffix);
        }
    }

    fn line(&mut self, indent: Rc<Indentation>, mode: Mode, kind: LineKind, doc: &'a Doc) {
        if kind == LineKind::AfterLineComment {
            if self
                .suffixes
                .iter()
                .any(|suffix| is_line_comment(suffix.doc()))
            {
                self.line(indent, Mode::Break, LineKind::Fresh, &FRESH_LINE);
            }

            return;
        }

        if mode == Mode::Flat {
            match kind {
                LineKind::Soft => return,

                LineKind::Space => {
                    self.out.push(' ');
                    self.column += 1;
                    return;
                }

                LineKind::Hard | LineKind::Fresh | LineKind::AfterLineComment | LineKind::Kept => {
                    self.remeasure = true;
                }
            }
        }

        if kind == LineKind::Fresh && self.at_line_start() {
            return;
        }

        if !self.suffixes.is_empty() {
            self.trim_trailing_spaces();
            self.stack.push(Command::new(indent, mode, doc));

            let pending: Vec<_> = self.suffixes.drain(..).rev().collect();

            self.stack.extend(pending);
            return;
        }

        self.trim_trailing_spaces();
        self.newline(&indent);
    }

    fn newline(&mut self, indent: &Rc<Indentation>) {
        self.out.push('\n');
        self.out.push_str(&indent.text);
        self.column = indent.width;
        self.line_start = Rc::clone(indent);
    }

    fn trim_trailing_spaces(&mut self) {
        let trimmed = self.out.trim_end_matches([' ', '\t']).len();

        self.column -= self.out[trimmed..].width();
        self.out.truncate(trimmed);
    }

    fn available(&self) -> usize {
        let pending: usize = self
            .suffixes
            .iter()
            .filter(|suffix| !is_line_comment(suffix.doc()))
            .map(|suffix| flat_width(suffix.doc()))
            .sum();
        self.options
            .max_width
            .saturating_sub(self.column)
            .saturating_sub(pending)
    }

    fn at_line_start(&self) -> bool {
        let tail = self.out.rsplit('\n').next().unwrap_or("");
        tail.chars().all(|ch| ch == ' ' || ch == '\t')
    }

    fn aligned(&self, indent: &Rc<Indentation>) -> Rc<Indentation> {
        if self.column <= indent.width {
            return Rc::clone(indent);
        }

        let padding = " ".repeat(self.column - indent.width);

        Indentation::nested(indent, format!("{}{padding}", indent.text), self.column)
    }

    fn deeper(&self, indent: &Rc<Indentation>, kind: IndentKind) -> Rc<Indentation> {
        let columns = match kind {
            IndentKind::Block => self.options.indent_width,
            IndentKind::Continuation => self.options.continuation_width,
        };
        let added = if self.options.use_tabs {
            let tabs = match kind {
                IndentKind::Block => 1,

                IndentKind::Continuation => {
                    (columns / self.options.indent_width.max(1)).max(usize::from(columns > 0))
                }
            };
            "\t".repeat(tabs)
        } else {
            " ".repeat(columns)
        };

        let width = if self.options.use_tabs {
            added.len() * self.options.indent_width
        } else {
            columns
        };

        Indentation::nested(
            indent,
            format!("{}{added}", indent.text),
            indent.width + width,
        )
    }
}

fn fits(mode: Mode, docs: &[&Doc], rest: &[Command<'_>], width: usize) -> bool {
    let mut remaining = isize::try_from(width).unwrap_or(isize::MAX);
    let mut rest_index = rest.len();
    let mut pending: Vec<(Mode, &Doc, bool)> =
        docs.iter().rev().map(|doc| (mode, *doc, false)).collect();

    loop {
        if remaining < 0 {
            return false;
        }

        let (mode, doc, from_rest) = if let Some(next) = pending.pop() {
            next
        } else {
            if rest_index == 0 {
                return true;
            }

            rest_index -= 1;

            let command = &rest[rest_index];

            match command.task {
                Task::Doc(doc) => (command.mode, doc, true),

                Task::Fill(parts) => {
                    pending.extend(parts.iter().rev().map(|part| (Mode::Break, part, true)));
                    continue;
                }

                Task::Remeasure => continue,
            }
        };

        match doc {
            Doc::Nil
            | Doc::BreakParent
            | Doc::FlushSuffixes
            | Doc::Line(LineKind::AfterLineComment) => {}
            Doc::Text(text) => remaining -= signed(text.width()),
            Doc::Verbatim(text) => match text.split_once('\n') {
                Some((first, _)) => return remaining - signed(first.width()) >= 0,
                None => remaining -= signed(text.width()),
            },
            Doc::Comment(comment) => match comment.one_line_text() {
                Some(line) => remaining -= signed(line.width()),
                None => return remaining - signed(comment_head_width()) >= 0,
            },

            Doc::Concat(parts) | Doc::Fill(parts) => {
                pending.extend(parts.iter().rev().map(|part| (mode, part, from_rest)));
            }

            Doc::Indent(_, inner) | Doc::Align(inner) => pending.push((mode, inner, from_rest)),
            Doc::Isolate(inner) => pending.push((Mode::Break, inner, from_rest)),

            Doc::Group { contents, broken } => {
                let mode = if *broken { Mode::Break } else { mode };

                pending.push((mode, contents, from_rest));
            }

            Doc::IfBreak { broken, flat } => {
                let chosen = if mode == Mode::Break { broken } else { flat };

                pending.push((mode, chosen, from_rest));
            }

            Doc::LineSuffix(inner) => {
                if !from_rest || !is_line_comment(inner) {
                    remaining -= signed(flat_width(inner));
                }
            }

            Doc::Choice {
                preferred,
                fallback,
            } => {
                let chosen = if mode == Mode::Flat {
                    preferred
                } else {
                    fallback
                };

                pending.push((mode, chosen, from_rest));
            }

            Doc::Line(kind) => {
                if mode == Mode::Break || matches!(kind, LineKind::Hard | LineKind::Fresh) {
                    return true;
                }

                if *kind == LineKind::Space {
                    remaining -= 1;
                }
            }
        }
    }
}

static FRESH_LINE: Doc = Doc::Line(LineKind::Fresh);
static SPACE_LINE: Doc = Doc::Line(LineKind::Space);

fn flat_width(doc: &Doc) -> usize {
    match doc {
        Doc::Text(text) | Doc::Verbatim(text) => text.split('\n').next().unwrap_or("").width(),
        Doc::Concat(parts) | Doc::Fill(parts) => parts.iter().map(flat_width).sum(),
        Doc::Group { contents, .. }
        | Doc::Indent(_, contents)
        | Doc::Align(contents)
        | Doc::Isolate(contents)
        | Doc::LineSuffix(contents) => flat_width(contents),
        Doc::IfBreak { flat, .. } => flat_width(flat),
        Doc::Choice { preferred, .. } => flat_width(preferred),
        Doc::Line(LineKind::Space) => 1,
        Doc::Comment(comment) => comment
            .one_line_text()
            .map_or_else(comment_head_width, |line| line.width()),
        Doc::Nil | Doc::BreakParent | Doc::FlushSuffixes | Doc::Line(_) => 0,
    }
}

fn comment_head_width() -> usize {
    "/**".len()
}

fn is_line_comment(doc: &Doc) -> bool {
    match doc {
        Doc::Text(text) => text.trim_start().starts_with("//"),
        Doc::Concat(parts) => parts
            .iter()
            .find(|part| !matches!(part, Doc::Text(text) if text.trim().is_empty()))
            .is_some_and(is_line_comment),
        _ => false,
    }
}

fn signed(width: usize) -> isize {
    isize::try_from(width).unwrap_or(isize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(max_width: usize) -> PrintOptions {
        PrintOptions {
            max_width,
            indent_width: 4,
            continuation_width: 8,
            use_tabs: false,
        }
    }

    fn call(name: &str, args: &[&str]) -> Doc {
        let args = Doc::join(
            &Doc::concat([Doc::text(","), Doc::line()]),
            args.iter().map(|arg| Doc::text(*arg)),
        );
        Doc::group(Doc::concat([
            Doc::text(name),
            Doc::text("("),
            Doc::continuation(Doc::concat([Doc::softline(), Doc::group(args)])),
            Doc::text(")"),
        ]))
    }

    #[test]
    fn a_group_that_fits_stays_flat() {
        let doc = call("foo", &["a", "b"]);

        assert_eq!(print(&doc, &options(80)), "foo(a, b)");
    }

    #[test]
    fn a_group_that_overflows_breaks_once() {
        let short = call("someLongFunctionName", &["a", "b"]);
        let doc = call("foo", &["alpha", "beta", "gamma"]);

        assert_eq!(
            print(&short, &options(20)),
            "someLongFunctionName(\n        a, b)"
        );
        assert_eq!(
            print(&doc, &options(12)),
            "foo(\n        alpha,\n        beta,\n        gamma)"
        );
    }

    #[test]
    fn hard_lines_do_not_break_the_enclosing_group() {
        let body = Doc::concat([
            Doc::text("() -> {"),
            Doc::indent(Doc::concat([Doc::hardline(), Doc::text("work();")])),
            Doc::hardline(),
            Doc::text("}"),
        ]);
        let hugged = Doc::concat([Doc::text("run("), body.clone(), Doc::text(")")]);
        let expanded = Doc::group(Doc::concat([
            Doc::text("run("),
            Doc::continuation(Doc::concat([Doc::softline(), body])),
            Doc::text(")"),
        ]));

        let doc = Doc::choice(hugged, expanded);

        assert_eq!(print(&doc, &options(80)), "run(() -> {\n    work();\n})");
        assert_eq!(
            print(&doc, &options(10)),
            "run(\n        () -> {\n            work();\n        })"
        );
    }

    fn filled_call(args: &[&str]) -> Doc {
        let mut parts = vec![Doc::Nil, Doc::softline()];

        for (index, arg) in args.iter().enumerate() {
            if index > 0 {
                parts.push(Doc::line());
            }
            if index + 1 < args.len() {
                parts.push(Doc::text(format!("{arg},")));
            } else {
                parts.push(Doc::text(*arg));
            }
        }
        Doc::group(Doc::concat([
            Doc::text("f("),
            Doc::continuation(Doc::fill(parts)),
            Doc::text(");"),
        ]))
    }

    #[test]
    fn a_fill_packs_items_after_the_open_delimiter() {
        let doc = filled_call(&["aa", "bb", "cc", "dd"]);

        assert_eq!(print(&doc, &options(80)), "f(aa, bb, cc, dd);");
        assert_eq!(print(&doc, &options(16)), "f(aa, bb, cc,\n        dd);");
    }

    #[test]
    fn the_last_fill_item_counts_what_follows_it() {
        let doc = filled_call(&["aa", "bb", "cc"]);

        assert_eq!(print(&doc, &options(13)), "f(aa, bb,\n        cc);");
    }

    #[test]
    fn line_suffixes_flush_before_the_next_newline() {
        let doc = Doc::concat([
            Doc::text("a;"),
            Doc::line_suffix(Doc::text(" // note")),
            Doc::BreakParent,
            Doc::hardline(),
            Doc::text("b;"),
        ]);

        assert_eq!(print(&doc, &options(80)), "a; // note\nb;");
    }

    #[test]
    fn a_flushed_suffix_that_spans_lines_ends_its_line() {
        let suffix =
            |text: &str| Doc::line_suffix(Doc::concat([Doc::space(), Doc::verbatim(text)]));
        let comment = Doc::concat([Doc::FlushSuffixes, Doc::text("/* b */")]);

        let single = Doc::concat([
            Doc::text("a"),
            suffix("/* a */"),
            Doc::space(),
            comment.clone(),
        ]);
        let spanning = Doc::concat([
            Doc::text("a"),
            suffix("/*\n*/"),
            Doc::space(),
            comment.clone(),
        ]);
        let glued = Doc::concat([Doc::text("a"), suffix("/* a */"), comment]);

        assert_eq!(print(&single, &options(80)), "a /* a */ /* b */");
        assert_eq!(print(&spanning, &options(80)), "a /*\n*/\n/* b */");
        assert_eq!(print(&glued, &options(80)), "a/* a */ /* b */");
    }

    fn aligned_call(use_tabs: bool) -> String {
        let items = Doc::join(
            &Doc::concat([Doc::text(","), Doc::line()]),
            ["int a", "int b"].map(Doc::text),
        );
        let doc = Doc::indent(Doc::concat([
            Doc::hardline(),
            Doc::group(Doc::concat([
                Doc::text("void f("),
                Doc::align(items),
                Doc::text(")"),
            ])),
        ]));

        print(
            &doc,
            &PrintOptions {
                use_tabs,
                ..options(12)
            },
        )
    }

    #[test]
    fn an_aligned_group_breaks_under_its_first_item() {
        assert_eq!(
            aligned_call(false),
            "\n    void f(int a,\n           int b)"
        );
        assert_eq!(aligned_call(true), "\n\tvoid f(int a,\n\t       int b)");
    }

    #[test]
    fn kept_lines_always_break_but_measure_like_soft_lines() {
        let chain = Doc::group(Doc::concat([
            Doc::text("items"),
            Doc::continuation(Doc::concat([
                Doc::kept_line(),
                Doc::text(".stream()"),
                Doc::kept_line(),
                Doc::text(".toList()"),
            ])),
        ]));
        let doc = Doc::group(Doc::concat([
            Doc::text("call("),
            Doc::continuation(Doc::concat([Doc::softline(), chain])),
            Doc::text(")"),
        ]));

        assert_eq!(
            print(&doc, &options(30)),
            "call(items\n                .stream()\n                .toList())"
        );
        assert_eq!(
            print(&doc, &options(20)),
            "call(\n        items\n                .stream()\n                .toList())"
        );
    }

    fn block(statement: Doc) -> Doc {
        Doc::isolate(Doc::concat([
            Doc::text("{"),
            Doc::indent(Doc::concat([Doc::hardline(), statement])),
            Doc::hardline(),
            Doc::text("}"),
        ]))
    }

    #[test]
    fn a_block_in_a_flat_list_indents_from_its_line() {
        let lambda = |name: &str| {
            Doc::concat([
                Doc::text(format!("{name} -> ")),
                block(Doc::text("work();")),
            ])
        };
        let args = Doc::join(
            &Doc::concat([Doc::text(","), Doc::line()]),
            [lambda("a"), lambda("b")],
        );
        let doc = Doc::indent(Doc::concat([
            Doc::hardline(),
            Doc::group(Doc::concat([
                Doc::text("run("),
                Doc::continuation(Doc::concat([Doc::softline(), Doc::group(args)])),
                Doc::text(");"),
            ])),
        ]));

        assert_eq!(
            print(&doc, &options(80)),
            "\n    run(a -> {\n        work();\n    }, b -> {\n        work();\n    });"
        );
    }

    #[test]
    fn a_group_after_a_block_in_a_flat_list_is_measured() {
        let lambda = Doc::concat([Doc::text("a -> "), block(Doc::text("work();"))]);
        let args = Doc::join(
            &Doc::concat([Doc::text(","), Doc::line()]),
            [lambda, call("other", &["alpha"])],
        );
        let doc = Doc::group(Doc::concat([
            Doc::text("run("),
            Doc::continuation(Doc::concat([Doc::softline(), Doc::group(args)])),
            Doc::text(");"),
        ]));

        assert_eq!(
            print(&doc, &options(14)),
            "run(a -> {\n    work();\n}, other(\n                alpha));"
        );
    }

    #[test]
    fn a_block_in_a_flat_group_measures_its_own_groups() {
        let statement = Doc::concat([
            Doc::group(Doc::text("y =")),
            Doc::space(),
            call("call", &["alpha", "beta", "gamma"]),
        ]);
        let doc = Doc::group(Doc::concat([
            Doc::text("x = "),
            block(statement),
            Doc::text(";"),
        ]));

        assert_eq!(
            print(&doc, &options(16)),
            "x = {\n    y = call(\n            alpha,\n            beta,\n            gamma)\n};"
        );
    }

    #[test]
    fn trailing_whitespace_is_trimmed() {
        let doc = Doc::concat([Doc::text("a  "), Doc::hardline(), Doc::text("b")]);

        assert_eq!(print(&doc, &options(80)), "a\nb");
    }
}
