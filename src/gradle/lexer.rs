use std::path::Path;

use crate::{
    error::{Error, Result},
    gradle::Dialect,
};

pub const MAX_TEMPLATE_DEPTH: usize = 64;

const OPERATORS: [&str; 37] = [
    "===", "!==", "..<", "<=>", "==~", ">>>", "<<=", ">>=", "**=", "?.", "?:", "::", "->", "==",
    "!=", "<=", ">=", "&&", "||", "++", "--", "+=", "-=", "*=", "/=", "%=", "..", "=~", "*.", ".&",
    ".@", "**", "!!", "<<", "&=", "|=", "^=",
];

const ZERO_WIDTH_NO_BREAK_SPACE: &[u8] = "\u{feff}".as_bytes();

const VALUE_KEYWORDS: [&str; 6] = ["return", "in", "case", "assert", "throw", "yield"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bracket {
    Brace,
    Paren,
    Square,
}

impl Bracket {
    pub fn open_char(self) -> char {
        match self {
            Self::Brace => '{',
            Self::Paren => '(',
            Self::Square => '[',
        }
    }

    pub fn close_char(self) -> char {
        match self {
            Self::Brace => '}',
            Self::Paren => ')',
            Self::Square => ']',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Identifier,
    Number,
    Literal,
    LineComment,
    BlockComment,
    Open(Bracket),
    Close(Bracket),
    Comma,
    Semicolon,
    Operator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start..self.end]
    }

    pub fn is_comment(&self) -> bool {
        matches!(self.kind, TokenKind::LineComment | TokenKind::BlockComment)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Escapes {
    Unescaped,
    Backslash,
    Slashy,
    DollarSlashy,
}

#[derive(Clone, Copy)]
struct Quote {
    open: usize,
    close: &'static [u8],
    escapes: Escapes,
    templates: bool,
    multiline: bool,
}

pub fn tokenize(source: &str, dialect: Dialect, path: &Path) -> Result<Vec<Token>> {
    let mut lexer = Lexer {
        source,
        bytes: source.as_bytes(),
        pos: 0,
        dialect,
        path,
        tokens: Vec::new(),
        template_depth: 0,
    };

    lexer.run(false)?;
    Ok(lexer.tokens)
}

pub fn line_of(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset.min(source.len())]
        .split(|&byte| byte == b'\n')
        .count()
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    dialect: Dialect,
    path: &'a Path,
    tokens: Vec<Token>,
    template_depth: usize,
}

impl Lexer<'_> {
    fn run(&mut self, inside_template: bool) -> Result<bool> {
        let mut braces = 0_usize;

        loop {
            self.skip_whitespace();

            let Some(&byte) = self.bytes.get(self.pos) else {
                return Ok(false);
            };

            if inside_template && byte == b'}' && braces == 0 {
                self.pos += 1;
                return Ok(true);
            }

            let start = self.pos;
            let kind = self.next_kind(byte)?;

            match kind {
                TokenKind::Open(Bracket::Brace) => braces += 1,
                TokenKind::Close(Bracket::Brace) => braces = braces.saturating_sub(1),
                _ => {}
            }

            self.tokens.push(Token {
                kind,
                start,
                end: self.pos,
            });
        }
    }

    fn skip_whitespace(&mut self) {
        loop {
            if self
                .peek(0)
                .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
            {
                self.pos += 1;
            } else if self.rest_starts_with(ZERO_WIDTH_NO_BREAK_SPACE) {
                self.pos += ZERO_WIDTH_NO_BREAK_SPACE.len();
            } else {
                break;
            }
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn rest_starts_with(&self, prefix: &[u8]) -> bool {
        self.bytes
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(prefix))
    }

    fn groovy(&self) -> bool {
        self.dialect == Dialect::Groovy
    }

    fn next_kind(&mut self, byte: u8) -> Result<TokenKind> {
        let next = self.peek(1);

        match byte {
            b'/' if next == Some(b'/') => Ok(self.line_comment()),
            b'/' if next == Some(b'*') => self.block_comment(),
            b'#' if self.at_file_start() && next == Some(b'!') => Ok(self.line_comment()),
            b'"' if self.rest_starts_with(b"\"\"\"") => self.quoted(Quote {
                open: 3,
                close: b"\"\"\"",
                escapes: if self.groovy() {
                    Escapes::Backslash
                } else {
                    Escapes::Unescaped
                },
                templates: true,
                multiline: true,
            }),
            b'"' => self.quoted(Quote {
                open: 1,
                close: b"\"",
                escapes: Escapes::Backslash,
                templates: true,
                multiline: false,
            }),
            b'\'' if self.groovy() && self.rest_starts_with(b"'''") => self.quoted(Quote {
                open: 3,
                close: b"'''",
                escapes: Escapes::Backslash,
                templates: false,
                multiline: true,
            }),
            b'\'' => self.quoted(Quote {
                open: 1,
                close: b"'",
                escapes: Escapes::Backslash,
                templates: false,
                multiline: false,
            }),
            b'`' if !self.groovy() => self.quoted(Quote {
                open: 1,
                close: b"`",
                escapes: Escapes::Unescaped,
                templates: false,
                multiline: false,
            }),
            b'$' if self.groovy() && next == Some(b'/') => self.quoted(Quote {
                open: 2,
                close: b"/$",
                escapes: Escapes::DollarSlashy,
                templates: true,
                multiline: true,
            }),
            b'/' if self.groovy() && self.expects_value() => self.quoted(Quote {
                open: 1,
                close: b"/",
                escapes: Escapes::Slashy,
                templates: true,
                multiline: true,
            }),
            b'0'..=b'9' => Ok(self.number()),
            b'{' => Ok(self.single(TokenKind::Open(Bracket::Brace))),
            b'(' => Ok(self.single(TokenKind::Open(Bracket::Paren))),
            b'[' => Ok(self.single(TokenKind::Open(Bracket::Square))),
            b'}' => Ok(self.single(TokenKind::Close(Bracket::Brace))),
            b')' => Ok(self.single(TokenKind::Close(Bracket::Paren))),
            b']' => Ok(self.single(TokenKind::Close(Bracket::Square))),
            b',' => Ok(self.single(TokenKind::Comma)),
            b';' => Ok(self.single(TokenKind::Semicolon)),
            _ if self.is_identifier_byte(byte) => Ok(self.identifier()),
            _ => Ok(self.operator()),
        }
    }

    fn at_file_start(&self) -> bool {
        self.tokens.is_empty() && self.template_depth == 0
    }

    fn single(&mut self, kind: TokenKind) -> TokenKind {
        self.pos += 1;
        kind
    }

    fn is_identifier_byte(&self, byte: u8) -> bool {
        byte.is_ascii_alphanumeric()
            || byte == b'_'
            || byte >= 0x80
            || (byte == b'$' && self.groovy())
    }

    fn expects_value(&self) -> bool {
        let previous = self.tokens.iter().rev().find(|token| !token.is_comment());

        previous.is_none_or(|token| match token.kind {
            TokenKind::Identifier => VALUE_KEYWORDS.contains(&token.text(self.source)),
            TokenKind::Number
            | TokenKind::Literal
            | TokenKind::Close(Bracket::Paren | Bracket::Square) => false,
            _ => true,
        })
    }

    fn line_comment(&mut self) -> TokenKind {
        while self.peek(0).is_some_and(|byte| byte != b'\n') {
            self.pos += 1;
        }
        TokenKind::LineComment
    }

    fn block_comment(&mut self) -> Result<TokenKind> {
        let start = self.pos;
        let nests = !self.groovy();
        let mut depth = 1_usize;

        self.pos += 2;

        while depth > 0 {
            if self.pos >= self.bytes.len() {
                return Err(self.unterminated(start));
            }
            if self.rest_starts_with(b"*/") {
                depth -= 1;
                self.pos += 2;
            } else if nests && self.rest_starts_with(b"/*") {
                depth += 1;
                self.pos += 2;
            } else {
                self.pos += 1;
            }
        }
        Ok(TokenKind::BlockComment)
    }

    fn quoted(&mut self, quote: Quote) -> Result<TokenKind> {
        let start = self.pos;

        self.pos += quote.open;

        loop {
            let Some(byte) = self.peek(0) else {
                return Err(self.unterminated(start));
            };
            let next = self.peek(1);

            if self.rest_starts_with(quote.close) {
                self.pos += quote.close.len();

                if quote.close == b"\"\"\"" && !self.groovy() {
                    while self.peek(0) == Some(b'"') {
                        self.pos += 1;
                    }
                }

                return Ok(TokenKind::Literal);
            }

            let escaped = match quote.escapes {
                Escapes::Backslash => byte == b'\\',
                Escapes::Slashy => byte == b'\\' && next == Some(b'/'),
                Escapes::DollarSlashy => byte == b'$' && matches!(next, Some(b'$' | b'/')),
                Escapes::Unescaped => false,
            };

            if escaped {
                self.pos += 2;
            } else if quote.templates && byte == b'$' && next == Some(b'{') {
                self.pos += 2;
                self.template(start)?;
            } else if !quote.multiline && byte == b'\n' {
                return Err(self.unterminated(start));
            } else {
                self.pos += 1;
            }
        }
    }

    fn template(&mut self, literal_start: usize) -> Result<()> {
        if self.template_depth >= MAX_TEMPLATE_DEPTH {
            return Err(Error::NestingTooDeep {
                path: self.path.to_path_buf(),
                line: line_of(self.source, literal_start),
                limit: MAX_TEMPLATE_DEPTH,
            });
        }

        let mark = self.tokens.len();

        self.template_depth += 1;

        let closed = self.run(true)?;

        self.template_depth -= 1;
        self.tokens.truncate(mark);

        if closed {
            Ok(())
        } else {
            Err(self.unterminated(literal_start))
        }
    }

    fn number(&mut self) -> TokenKind {
        let start = self.pos;
        let hex = self.rest_starts_with(b"0x") || self.rest_starts_with(b"0X");
        let mut seen_dot = false;

        while let Some(byte) = self.peek(0) {
            let after_exponent =
                self.pos > start && matches!(self.bytes[self.pos - 1], b'e' | b'E');
            let exponent_sign = !hex
                && matches!(byte, b'+' | b'-')
                && after_exponent
                && self.peek(1).is_some_and(|digit| digit.is_ascii_digit());
            let fraction = byte == b'.'
                && !seen_dot
                && !hex
                && self.peek(1).is_some_and(|digit| digit.is_ascii_digit());

            if byte.is_ascii_alphanumeric() || byte == b'_' || exponent_sign {
                self.pos += 1;
            } else if fraction {
                seen_dot = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        TokenKind::Number
    }

    fn identifier(&mut self) -> TokenKind {
        while self
            .peek(0)
            .is_some_and(|byte| self.is_identifier_byte(byte))
            && !self.rest_starts_with(ZERO_WIDTH_NO_BREAK_SPACE)
        {
            self.pos += 1;
        }
        TokenKind::Identifier
    }

    fn operator(&mut self) -> TokenKind {
        let length = OPERATORS
            .iter()
            .find(|operator| self.rest_starts_with(operator.as_bytes()))
            .map_or(1, |operator| operator.len());

        self.pos += length;
        TokenKind::Operator
    }

    fn unterminated(&self, start: usize) -> Error {
        Error::UnterminatedLiteral {
            path: self.path.to_path_buf(),
            line: line_of(self.source, start),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str, dialect: Dialect) -> Vec<(TokenKind, String)> {
        tokenize(source, dialect, Path::new("build.gradle"))
            .unwrap()
            .into_iter()
            .map(|token| (token.kind, token.text(source).to_owned()))
            .collect()
    }

    fn texts(source: &str, dialect: Dialect) -> Vec<String> {
        kinds(source, dialect)
            .into_iter()
            .map(|(_, text)| text)
            .collect()
    }

    #[test]
    fn templates_with_nested_braces_and_strings_are_one_literal() {
        let source = r#"x = "a ${ map { "}" + it["k"] } } b" + 1"#;

        let tokens = texts(source, Dialect::Kotlin);

        assert_eq!(
            tokens,
            vec!["x", "=", r#""a ${ map { "}" + it["k"] } } b""#, "+", "1"]
        );
    }

    #[test]
    fn groovy_slashy_strings_only_where_a_value_is_expected() {
        let slashy = texts("def r = /a\\/b/ + x", Dialect::Groovy);
        let division = texts("def r = a / b / c", Dialect::Groovy);
        let after_paren = texts("f(x) / 2", Dialect::Groovy);

        assert_eq!(slashy, vec!["def", "r", "=", "/a\\/b/", "+", "x"]);
        assert_eq!(division, vec!["def", "r", "=", "a", "/", "b", "/", "c"]);
        assert_eq!(after_paren, vec!["f", "(", "x", ")", "/", "2"]);
    }

    #[test]
    fn dollar_slashy_and_triple_strings_span_lines() {
        let source = "def a = $/x\n$/ y $$ /$\ndef b = '''p\nq'''\ndef c = \"\"\"${1}\n\"\"\"";

        let tokens = texts(source, Dialect::Groovy);

        assert_eq!(
            tokens,
            vec![
                "def",
                "a",
                "=",
                "$/x\n$/ y $$ /$",
                "def",
                "b",
                "=",
                "'''p\nq'''",
                "def",
                "c",
                "=",
                "\"\"\"${1}\n\"\"\""
            ]
        );
    }

    #[test]
    fn kotlin_raw_strings_close_on_the_last_quote_run() {
        let tokens = texts("val s = \"\"\"a\\\"\"\"\"\"", Dialect::Kotlin);

        assert_eq!(tokens, vec!["val", "s", "=", "\"\"\"a\\\"\"\"\"\""]);
    }

    #[test]
    fn kotlin_block_comments_nest_and_groovy_ones_do_not() {
        let kotlin = texts("/* a /* b */ c */ x", Dialect::Kotlin);
        let groovy = texts("/* a /* b */ c", Dialect::Groovy);

        assert_eq!(kotlin, vec!["/* a /* b */ c */", "x"]);
        assert_eq!(groovy, vec!["/* a /* b */", "c"]);
    }

    #[test]
    fn numbers_operators_and_brackets() {
        let tokens = kinds("a?.b(1.5e+3, 0x1F..2) ?: c[0]", Dialect::Kotlin);

        let expected = vec![
            (TokenKind::Identifier, "a"),
            (TokenKind::Operator, "?."),
            (TokenKind::Identifier, "b"),
            (TokenKind::Open(Bracket::Paren), "("),
            (TokenKind::Number, "1.5e+3"),
            (TokenKind::Comma, ","),
            (TokenKind::Number, "0x1F"),
            (TokenKind::Operator, ".."),
            (TokenKind::Number, "2"),
            (TokenKind::Close(Bracket::Paren), ")"),
            (TokenKind::Operator, "?:"),
            (TokenKind::Identifier, "c"),
            (TokenKind::Open(Bracket::Square), "["),
            (TokenKind::Number, "0"),
            (TokenKind::Close(Bracket::Square), "]"),
        ];

        assert_eq!(
            tokens,
            expected
                .into_iter()
                .map(|(kind, text)| (kind, text.to_owned()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn unterminated_literals_report_their_line() {
        let cases = [
            ("a\nb = \"open\nc", Dialect::Kotlin, 2),
            ("x\n'''never", Dialect::Groovy, 2),
            ("/* open", Dialect::Groovy, 1),
            ("s = \"${ a \"", Dialect::Kotlin, 1),
            ("r = /abc", Dialect::Groovy, 1),
        ];

        for (source, dialect, expected) in cases {
            let error = tokenize(source, dialect, Path::new("x")).unwrap_err();

            assert!(
                matches!(error, Error::UnterminatedLiteral { line, .. } if line == expected),
                "{source:?} gave {error:?}"
            );
        }
    }

    #[test]
    fn deep_templates_are_refused() {
        let source = "\"${".repeat(MAX_TEMPLATE_DEPTH + 2);

        let error = tokenize(&source, Dialect::Kotlin, Path::new("x")).unwrap_err();

        assert!(matches!(error, Error::NestingTooDeep { .. }));
    }

    #[test]
    fn shebang_is_a_comment() {
        let tokens = kinds("#!/usr/bin/env kotlin\nx", Dialect::Kotlin);

        assert_eq!(tokens[0].0, TokenKind::LineComment);
        assert_eq!(tokens[1].1, "x");
    }
}
