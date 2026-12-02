use std::{ops::Range, path::Path};

use crate::{
    config::Style,
    error::{Error, Result},
    gradle::{
        Dialect,
        lexer::{self, Bracket, Token, TokenKind},
        sort,
    },
};

const CONTINUATION_STARTS: [&str; 8] = [".", "?.", "&&", "||", "?:", "*.", ".&", ".@"];

const CONTINUATION_ENDS: [&str; 33] = [
    "=", "+", "-", "/", "%", "&&", "||", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=",
    "?:", ".", "?.", "..", "..<", "===", "!==", "=~", "==~", "<=>", "**", "<<", ">>>", "&=", "|=",
    "^=", "**=",
];

const SPACED_KEYWORDS: [&str; 6] = ["if", "for", "while", "when", "catch", "switch"];

const OFF_DIRECTIVES: [&str; 2] = ["@formatter:off", "java-formatter:off"];

const ON_DIRECTIVES: [&str; 2] = ["@formatter:on", "java-formatter:on"];

const DEPENDENCIES_BLOCK: &str = "dependencies";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub kind: LineKind,
    pub declaration: Option<Declaration>,
}

impl Line {
    fn blank() -> Self {
        Self {
            text: String::new(),
            kind: LineKind::Blank,
            declaration: None,
        }
    }

    fn verbatim(text: String) -> Self {
        Self {
            text,
            kind: LineKind::Verbatim,
            declaration: None,
        }
    }

    fn opens_brace(&self) -> bool {
        matches!(
            self.kind,
            LineKind::Code {
                opens_brace: true,
                ..
            }
        )
    }

    fn closes_brace(&self) -> bool {
        matches!(
            self.kind,
            LineKind::Code {
                closes_brace: true,
                ..
            }
        )
    }

    fn continued(&self) -> bool {
        matches!(
            self.kind,
            LineKind::Code {
                continued: true,
                ..
            }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Blank,
    Verbatim,
    Code {
        opens_brace: bool,
        closes_brace: bool,
        continued: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub block: usize,
    pub configuration: String,
    pub rest: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Toggle {
    Off,
    On,
}

#[derive(Clone, Copy)]
enum Cover {
    Literal,
    Comment { first_line: usize },
}

struct Open {
    bracket: Bracket,
    indent: usize,
    hanging: bool,
    line: usize,
    dependencies: Option<usize>,
}

struct Layout {
    spans: Vec<Range<usize>>,
    token_ranges: Vec<Range<usize>>,
    covers: Vec<Option<Cover>>,
    formatter_off: Vec<bool>,
}

impl Layout {
    fn new(source: &str, tokens: &[Token]) -> Self {
        let mut spans = Vec::new();
        let mut start = 0;

        for segment in source.split_terminator('\n') {
            spans.push(start..start + segment.len());
            start += segment.len() + 1;
        }

        let starts: Vec<usize> = spans.iter().map(|span| span.start).collect();
        let line_of = |offset: usize| starts.partition_point(|&start| start <= offset) - 1;

        let mut token_ranges = vec![0..0; spans.len()];
        let mut covers = vec![None; spans.len()];
        let mut toggles = vec![None; spans.len()];

        for (index, token) in tokens.iter().enumerate() {
            let first = line_of(token.start);
            let last = line_of(token.end.saturating_sub(1).max(token.start));

            if token_ranges[first].is_empty() {
                token_ranges[first] = index..index + 1;
            } else {
                token_ranges[first].end = index + 1;
            }

            let cover = if token.is_comment() {
                Cover::Comment { first_line: first }
            } else {
                Cover::Literal
            };

            for covered in covers.iter_mut().take(last + 1).skip(first + 1) {
                *covered = Some(cover);
            }

            if token.is_comment()
                && let Some(toggle) = directive(token.text(source))
            {
                toggles[first] = Some(toggle);
            }
        }

        let mut off = false;

        let formatter_off = toggles
            .iter()
            .map(|toggle| match toggle {
                Some(Toggle::On) => {
                    off = false;
                    false
                }
                Some(Toggle::Off) => {
                    let verbatim = off;

                    off = true;
                    verbatim
                }
                None => off,
            })
            .collect();

        Self {
            spans,
            token_ranges,
            covers,
            formatter_off,
        }
    }
}

fn directive(comment: &str) -> Option<Toggle> {
    let body = comment
        .strip_prefix("//")
        .or_else(|| {
            comment
                .strip_prefix("/*")
                .and_then(|inner| inner.strip_suffix("*/"))
        })?
        .trim();

    if OFF_DIRECTIVES.contains(&body) {
        Some(Toggle::Off)
    } else if ON_DIRECTIVES.contains(&body) {
        Some(Toggle::On)
    } else {
        None
    }
}

pub fn format(source: &str, dialect: Dialect, style: &Style, path: &Path) -> Result<String> {
    let tokens = lexer::tokenize(source, dialect, path)?;
    let layout = Layout::new(source, &tokens);

    let formatter = Formatter {
        source,
        tokens: &tokens,
        layout: &layout,
        style,
        path,
        stack: Vec::new(),
        last_significant: None,
        blocks: 0,
        indentations: vec![None; layout.spans.len()],
    };
    let lines = formatter.lines()?;
    let mut lines = collapse_blank_lines(lines, style.max_blank_lines);

    if style.gradle.sort_dependencies {
        sort::sort_dependency_runs(&mut lines);
    }

    Ok(render(&lines))
}

fn render(lines: &[Line]) -> String {
    let mut out = String::new();

    for line in lines {
        out.push_str(line.text.trim_end_matches('\r'));
        out.push('\n');
    }
    out
}

fn collapse_blank_lines(lines: Vec<Line>, max_blank_lines: usize) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::with_capacity(lines.len());
    let mut pending = 0_usize;

    for line in lines {
        if line.kind == LineKind::Blank {
            pending += 1;
            continue;
        }

        let after_open = out.last().is_some_and(Line::opens_brace);

        if !out.is_empty() && !after_open && !line.closes_brace() {
            out.extend((0..pending.min(max_blank_lines)).map(|_| Line::blank()));
        }
        pending = 0;
        out.push(line);
    }
    while out.last().is_some_and(|line| line.text.trim().is_empty()) {
        out.pop();
    }
    out
}

pub fn indentation(columns: usize, style: &Style) -> String {
    if style.use_tabs && style.indent_width > 0 {
        let mut out = "\t".repeat(columns / style.indent_width);

        out.push_str(&" ".repeat(columns % style.indent_width));
        out
    } else {
        " ".repeat(columns)
    }
}

fn leading_whitespace(text: &str) -> &str {
    &text[..text.len() - text.trim_start_matches([' ', '\t']).len()]
}

struct Formatter<'a> {
    source: &'a str,
    tokens: &'a [Token],
    layout: &'a Layout,
    style: &'a Style,
    path: &'a Path,
    stack: Vec<Open>,
    last_significant: Option<Token>,
    blocks: usize,
    indentations: Vec<Option<(String, String)>>,
}

impl Formatter<'_> {
    fn lines(mut self) -> Result<Vec<Line>> {
        let mut lines = Vec::with_capacity(self.layout.spans.len());

        for index in 0..self.layout.spans.len() {
            let span = self.layout.spans[index].clone();
            let raw = &self.source[span.clone()];
            let line_tokens = &self.tokens[self.layout.token_ranges[index].clone()];

            let line = if let Some(cover) = self.layout.covers[index] {
                let indent = self.base().0;

                self.consume_all(line_tokens, indent, index)?;
                Line::verbatim(self.covered_text(cover, raw))
            } else if self.layout.formatter_off[index] {
                let indent = self.base().0;

                self.consume_all(line_tokens, indent, index)?;
                Line::verbatim(raw.to_owned())
            } else if line_tokens.is_empty() {
                Line::blank()
            } else {
                self.code_line(index, span, line_tokens)?
            };

            lines.push(line);
        }

        if let Some(open) = self.stack.last() {
            return Err(Error::UnbalancedDelimiter {
                path: self.path.to_path_buf(),
                delimiter: open.bracket.open_char(),
                line: open.line + 1,
            });
        }

        for index in 1..lines.len() {
            if lines[index].continued() {
                lines[index - 1].declaration = None;
            }
        }
        Ok(lines)
    }

    fn covered_text(&self, cover: Cover, raw: &str) -> String {
        let Cover::Comment { first_line } = cover else {
            return raw.to_owned();
        };

        if raw.trim().is_empty() {
            return String::new();
        }

        match &self.indentations[first_line] {
            Some((old, new)) if raw.starts_with(old.as_str()) => {
                format!("{new}{}", &raw[old.len()..]).trim_end().to_owned()
            }
            _ => raw.trim_end().to_owned(),
        }
    }

    fn base(&self) -> (usize, bool) {
        match self.stack.last() {
            None => (0, false),
            Some(open) if open.bracket == Bracket::Brace || open.hanging => {
                (open.indent + self.style.indent_width, false)
            }
            Some(open) => (open.indent + self.style.continuation_width, true),
        }
    }

    fn innermost(&self) -> Option<Bracket> {
        self.stack.last().map(|open| open.bracket)
    }

    fn starts_continuation(&self, first: &Token) -> bool {
        let text = first.text(self.source);
        let in_parens = matches!(self.innermost(), Some(Bracket::Paren | Bracket::Square));

        first.kind == TokenKind::Operator
            && (CONTINUATION_STARTS.contains(&text) || (text == "+" && in_parens))
    }

    fn ends_continuation(&self, token: &Token) -> bool {
        match token.kind {
            TokenKind::Operator => CONTINUATION_ENDS.contains(&token.text(self.source)),
            TokenKind::Comma => matches!(self.innermost(), None | Some(Bracket::Brace)),
            _ => false,
        }
    }

    fn code_line(
        &mut self,
        index: usize,
        span: Range<usize>,
        line_tokens: &[Token],
    ) -> Result<Line> {
        let first = line_tokens[0];
        let closes = matches!(first.kind, TokenKind::Close(_));
        let enclosing_block = self.stack.last().and_then(|open| open.dependencies);
        let depth = self.stack.len();

        let (indent, continued) = if closes {
            (self.stack.last().map_or(0, |open| open.indent), false)
        } else {
            let (base, inside_continuation) = self.base();
            let continued = !inside_continuation
                && (self.starts_continuation(&first)
                    || self
                        .last_significant
                        .is_some_and(|token| self.ends_continuation(&token)));
            let extra = if continued {
                self.style.continuation_width
            } else {
                0
            };
            (base + extra, continued)
        };

        let prefix = indentation(indent, self.style);

        self.indentations[index] = Some((
            leading_whitespace(&self.source[span.clone()]).to_owned(),
            prefix.clone(),
        ));

        let shallowest = self.consume_all(line_tokens, indent, index)?;

        let text = self.render_tokens(prefix.clone(), line_tokens, span.end);
        let last = line_tokens
            .iter()
            .rev()
            .find(|token| !token.is_comment())
            .copied();

        let single_line = line_tokens.iter().all(|token| token.end <= span.end);
        let balanced = shallowest == depth && self.stack.len() == depth;
        let ends_open = last.is_some_and(|token| self.ends_continuation(&token));
        let commented = line_tokens.iter().any(Token::is_comment);

        let declaration = enclosing_block
            .filter(|_| {
                first.kind == TokenKind::Identifier
                    && single_line
                    && balanced
                    && !continued
                    && !ends_open
                    && !commented
            })
            .map(|block| {
                let configuration = first.text(self.source).to_owned();
                let rest = text[prefix.len() + configuration.len()..].to_owned();
                Declaration {
                    block,
                    configuration,
                    rest,
                }
            });

        Ok(Line {
            text,
            kind: LineKind::Code {
                opens_brace: last
                    .is_some_and(|token| token.kind == TokenKind::Open(Bracket::Brace)),
                closes_brace: first.kind == TokenKind::Close(Bracket::Brace),
                continued,
            },
            declaration,
        })
    }

    fn consume_all(&mut self, line_tokens: &[Token], indent: usize, line: usize) -> Result<usize> {
        let mut shallowest = self.stack.len();
        let mut opener_indent = indent;

        for (position, token) in line_tokens.iter().enumerate() {
            let hanging = line_tokens[position + 1..].iter().all(Token::is_comment);
            let previous = position.checked_sub(1).map(|before| line_tokens[before]);

            if let Some(closed) = self.consume(token, opener_indent, hanging, line, previous)? {
                opener_indent = opener_indent.min(closed);
            }
            shallowest = shallowest.min(self.stack.len());
        }
        Ok(shallowest)
    }

    fn consume(
        &mut self,
        token: &Token,
        indent: usize,
        hanging: bool,
        line: usize,
        previous: Option<Token>,
    ) -> Result<Option<usize>> {
        let closed = match token.kind {
            TokenKind::Open(bracket) => {
                let names_dependencies = previous.is_some_and(|before| {
                    before.kind == TokenKind::Identifier
                        && before.text(self.source) == DEPENDENCIES_BLOCK
                });
                let dependencies = (bracket == Bracket::Brace && hanging && names_dependencies)
                    .then(|| {
                        self.blocks += 1;
                        self.blocks
                    });

                self.stack.push(Open {
                    bracket,
                    indent,
                    hanging,
                    line,
                    dependencies,
                });
                None
            }
            TokenKind::Close(bracket) => match self.stack.pop() {
                Some(open) if open.bracket == bracket => Some(open.indent),
                _ => {
                    return Err(Error::UnbalancedDelimiter {
                        path: self.path.to_path_buf(),
                        delimiter: bracket.close_char(),
                        line: lexer::line_of(self.source, token.start),
                    });
                }
            },
            _ => None,
        };

        if !token.is_comment() {
            self.last_significant = Some(*token);
        }
        Ok(closed)
    }

    fn render_tokens(&self, mut text: String, line_tokens: &[Token], line_end: usize) -> String {
        for (position, token) in line_tokens.iter().enumerate() {
            if let Some(previous) = position.checked_sub(1).map(|before| &line_tokens[before]) {
                let original = &self.source[previous.end..token.start];

                text.push_str(self.gap(previous, token, original));
            }
            text.push_str(&self.source[token.start..token.end.min(line_end)]);
        }
        text
    }

    fn gap(&self, previous: &Token, next: &Token, original: &str) -> &'static str {
        let kept = if original.is_empty() { "" } else { " " };
        let is_assignment =
            |token: &Token| token.kind == TokenKind::Operator && token.text(self.source) == "=";

        if previous.is_comment() || next.is_comment() {
            kept
        } else if next.kind == TokenKind::Comma {
            ""
        } else if previous.kind == TokenKind::Comma {
            if matches!(next.kind, TokenKind::Close(_)) {
                kept
            } else {
                " "
            }
        } else if is_assignment(previous)
            || is_assignment(next)
            || self.opens_block_after(previous, next)
            || self.keyword_before_paren(previous, next)
        {
            " "
        } else {
            kept
        }
    }

    fn opens_block_after(&self, previous: &Token, next: &Token) -> bool {
        next.kind == TokenKind::Open(Bracket::Brace) && self.precedes_block(previous)
    }

    fn keyword_before_paren(&self, previous: &Token, next: &Token) -> bool {
        previous.kind == TokenKind::Identifier
            && SPACED_KEYWORDS.contains(&previous.text(self.source))
            && next.kind == TokenKind::Open(Bracket::Paren)
    }

    fn precedes_block(&self, token: &Token) -> bool {
        match token.kind {
            TokenKind::Identifier | TokenKind::Close(Bracket::Paren | Bracket::Square) => true,
            TokenKind::Operator => matches!(token.text(self.source), ">" | "->"),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groovy(source: &str) -> String {
        format(
            source,
            Dialect::Groovy,
            &Style::default(),
            Path::new("build.gradle"),
        )
        .unwrap()
    }

    fn kotlin(source: &str) -> String {
        format(
            source,
            Dialect::Kotlin,
            &Style::default(),
            Path::new("build.gradle.kts"),
        )
        .unwrap()
    }

    fn sorted(source: &str, dialect: Dialect) -> String {
        let mut style = Style::default();

        style.gradle.sort_dependencies = true;
        format(source, dialect, &style, Path::new("build.gradle")).unwrap()
    }

    #[test]
    fn reindents_by_bracket_depth() {
        let source = "plugins {\nid 'java'\n}\nandroid {\n  defaultConfig {\n          minSdk = 24\n  }\n}\n";

        let formatted = groovy(source);

        assert_eq!(
            formatted,
            "plugins {\n    id 'java'\n}\nandroid {\n    defaultConfig {\n        minSdk = 24\n    }\n}\n"
        );
    }

    #[test]
    fn several_openers_on_one_line_indent_once() {
        let source = "foo(bar {\nbaz()\n})\n";

        let formatted = kotlin(source);

        assert_eq!(formatted, "foo(bar {\n    baz()\n})\n");
    }

    #[test]
    fn continuation_lines_use_continuation_width() {
        let source = "tasks.withType<Test>()\n.configureEach {\nuseJUnitPlatform()\n}\nval x =\nfoo\nval y = listOf(\"a\",\n\"b\")\n";

        let formatted = kotlin(source);

        assert_eq!(
            formatted,
            "tasks.withType<Test>()\n        .configureEach {\n            useJUnitPlatform()\n        }\nval x =\n        foo\nval y = listOf(\"a\",\n        \"b\")\n"
        );
    }

    #[test]
    fn hanging_argument_lists_use_block_indent() {
        let source = "dependencies {\nimplementation(\n\"a:b:1\",\n)\n}\n";

        let formatted = kotlin(source);

        assert_eq!(
            formatted,
            "dependencies {\n    implementation(\n        \"a:b:1\",\n    )\n}\n"
        );
    }

    #[test]
    fn groovy_command_arguments_continue_after_comma() {
        let source = "dependencies {\nimplementation group: 'g',\nname: 'a'\n}\n";

        let formatted = groovy(source);

        assert_eq!(
            formatted,
            "dependencies {\n    implementation group: 'g',\n            name: 'a'\n}\n"
        );
    }

    #[test]
    fn normalises_spacing_outside_literals() {
        let source = "if(x){\nversion='1.0'\nfoo(a,b ,  c)\nbar(name=\"a  b\")  // keep  this\n}\n";

        let formatted = kotlin(source);

        assert_eq!(
            formatted,
            "if (x) {\n    version = '1.0'\n    foo(a, b, c)\n    bar(name = \"a  b\") // keep  this\n}\n"
        );
    }

    #[test]
    fn equality_operators_are_left_alone() {
        let formatted = kotlin("if (a==b && c!=d) x=1\n");

        assert_eq!(formatted, "if (a==b && c!=d) x = 1\n");
    }

    #[test]
    fn template_braces_do_not_count_as_brackets() {
        let source = "task hello {\ndoLast {\nprintln \"${project.name} { ${[1, 2].collect { it }}\"\n}\n}\n";

        let formatted = groovy(source);

        assert_eq!(
            formatted,
            "task hello {\n    doLast {\n        println \"${project.name} { ${[1, 2].collect { it }}\"\n    }\n}\n"
        );
    }

    #[test]
    fn multi_line_strings_are_verbatim() {
        let source =
            "foo {\n  val s = \"\"\"\n  keep   \n     this\n\"\"\".trimIndent()\nbar()\n}\n";

        let formatted = kotlin(source);

        assert_eq!(
            formatted,
            "foo {\n    val s = \"\"\"\n  keep   \n     this\n\"\"\".trimIndent()\n    bar()\n}\n"
        );
    }

    #[test]
    fn slashy_strings_keep_their_contents() {
        let source = "def pattern = /a{2}\\/b(/\nif (x){\ny = pattern\n}\n";

        let formatted = groovy(source);

        assert_eq!(
            formatted,
            "def pattern = /a{2}\\/b(/\nif (x) {\n    y = pattern\n}\n"
        );
    }

    #[test]
    fn block_comments_shift_with_their_first_line() {
        let source = "foo {\n/**\n * doc\n */\nbar()\n}\n";

        let formatted = groovy(source);

        assert_eq!(
            formatted,
            "foo {\n    /**\n     * doc\n     */\n    bar()\n}\n"
        );
    }

    #[test]
    fn blank_lines_are_collapsed_and_trimmed_at_block_edges() {
        let source = "\n\nfoo {\n\n\na()\n\n\n\nb()   \n\n}\n\n\nbar()\n\n";

        let formatted = groovy(source);

        assert_eq!(formatted, "foo {\n    a()\n\n    b()\n}\n\nbar()\n");
    }

    #[test]
    fn formatter_off_regions_pass_through() {
        let source = "foo {\n// @formatter:off\n   keep(  this  )   \n\n\n  and  =  this\n// @formatter:on\nx=1\n}\n";

        let formatted = groovy(source);

        assert_eq!(
            formatted,
            "foo {\n    // @formatter:off\n   keep(  this  )   \n\n\n  and  =  this\n    // @formatter:on\n    x = 1\n}\n"
        );
    }

    #[test]
    fn java_formatter_directives_work_too() {
        let source = "/* java-formatter:off */\na  =  1\n/* java-formatter:on */\nb  =  2\n";

        let formatted = kotlin(source);

        assert_eq!(
            formatted,
            "/* java-formatter:off */\na  =  1\n/* java-formatter:on */\nb = 2\n"
        );
    }

    #[test]
    fn unbalanced_brackets_are_errors() {
        let cases = [("foo {\n", '{', 1), ("a()\n)\n", ')', 2), ("x(]\n", ']', 1)];

        for (source, expected_delimiter, expected_line) in cases {
            let error =
                format(source, Dialect::Groovy, &Style::default(), Path::new("b")).unwrap_err();

            assert!(
                matches!(
                    error,
                    Error::UnbalancedDelimiter { delimiter, line, .. }
                        if delimiter == expected_delimiter && line == expected_line
                ),
                "{source:?} gave {error:?}"
            );
        }
    }

    #[test]
    fn empty_input_stays_empty() {
        assert_eq!(groovy(""), "");
        assert_eq!(groovy("\n\n  \n"), "");
    }

    #[test]
    fn tabs_indent_when_requested() {
        let style = Style {
            use_tabs: true,

            ..Style::default()
        };

        let formatted = format(
            "a {\nb {\nc\n}\n}\n",
            Dialect::Groovy,
            &style,
            Path::new("b"),
        )
        .unwrap();

        assert_eq!(formatted, "a {\n\tb {\n\t\tc\n\t}\n}\n");
    }

    #[test]
    fn sorts_runs_inside_dependencies() {
        let source = "dependencies {\n    testImplementation 'junit:junit:4'\n    implementation 'b:b:1'\n    api 'z:z:1'\n    implementation 'a:a:1'\n\n    // tools\n    kapt 'k:k:1'\n    annotationProcessor 'p:p:1'\n}\n";

        let formatted = sorted(source, Dialect::Groovy);

        assert_eq!(
            formatted,
            "dependencies {\n    api 'z:z:1'\n    implementation 'a:a:1'\n    implementation 'b:b:1'\n    testImplementation 'junit:junit:4'\n\n    // tools\n    annotationProcessor 'p:p:1'\n    kapt 'k:k:1'\n}\n"
        );
    }

    #[test]
    fn sorting_never_crosses_multi_line_statements_or_comments() {
        let source = "dependencies {\n    implementation(\"z:z:1\")\n    implementation(\"y:y:1\") {\n        exclude(group = \"x\")\n    }\n    implementation(\"b:b:1\") // why\n    implementation(\"a:a:1\")\n    api(\"c:c:1\")\n}\nother {\n    b()\n    a()\n}\n";

        let formatted = sorted(source, Dialect::Kotlin);

        assert_eq!(
            formatted,
            "dependencies {\n    implementation(\"z:z:1\")\n    implementation(\"y:y:1\") {\n        exclude(group = \"x\")\n    }\n    implementation(\"b:b:1\") // why\n    api(\"c:c:1\")\n    implementation(\"a:a:1\")\n}\nother {\n    b()\n    a()\n}\n"
        );
    }

    #[test]
    fn sorting_reaches_nested_dependency_blocks() {
        let source = "buildscript {\n    dependencies {\n        classpath 'b:b:1'\n        classpath 'a:a:1'\n    }\n}\n";

        let formatted = sorted(source, Dialect::Groovy);

        assert_eq!(
            formatted,
            "buildscript {\n    dependencies {\n        classpath 'a:a:1'\n        classpath 'b:b:1'\n    }\n}\n"
        );
    }

    #[test]
    fn sorting_is_off_by_default() {
        let source = "dependencies {\n    b 'x'\n    a 'y'\n}\n";

        assert_eq!(groovy(source), source);
    }

    #[test]
    fn fuzzer_findings_stay_fixed() {
        let cases = [
            ("a()\r", "a()\n"),
            (
                "// @formatter:off\nkeep  this\n\n\n",
                "// @formatter:off\nkeep  this\n",
            ),
            (" #!shebang\nx\n", "#!shebang\nx\n"),
            ("\n\n\u{feff}a=1\n", "a = 1\n"),
        ];

        for (source, expected) in cases {
            let once = groovy(source);

            assert_eq!(once, expected, "{source:?}");
            assert_eq!(groovy(&once), once, "{source:?}");
        }
    }

    #[test]
    fn formatting_is_idempotent() {
        let sources = [
            "a{\nb(c,\nd)\n.e()\n}\n",
            "val x = foo(\n  1,\n  2\n) +\nbar\n",
            "def r = /x/\nr =~ /y/\nprintln \"${r}\"\n",
            "foo {\n/* a\n   b */\n}\n",
        ];

        for source in sources {
            let once = kotlin(
                source
                    .replace("/x/", "\"x\"")
                    .replace("/y/", "\"y\"")
                    .as_str(),
            );
            let twice = kotlin(&once);
            let groovy_once = groovy(source);
            let groovy_twice = groovy(&groovy_once);

            assert_eq!(once, twice, "kotlin {source:?}");
            assert_eq!(groovy_once, groovy_twice, "groovy {source:?}");
        }
    }
}
