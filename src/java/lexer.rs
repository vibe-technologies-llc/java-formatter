use std::ops::Range;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum TokenKind {
    Ident,
    Keyword,
    IntLit,
    FloatLit,
    CharLit,
    StringLit,
    TextBlock,
    Op,
    Unknown,
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriviaKind {
    Whitespace,
    LineComment,
    BlockComment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trivia {
    pub kind: TriviaKind,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug)]
pub struct Lexed<'a> {
    pub source: &'a str,
    pub tokens: Vec<Token>,
    pub trivia: Vec<Trivia>,
    pub leading: Vec<Range<u32>>,
    pub unterminated: Option<u32>,
}

pub const KEYWORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "true",
    "try",
    "void",
    "volatile",
    "while",
];

const OPERATORS: &[&str] = &[
    "...", "<<=", "->", "::", "++", "--", "&&", "||", "==", "!=", "<=", "+=", "-=", "*=", "/=",
    "&=", "|=", "^=", "%=", "<<", "(", ")", "{", "}", "[", "]", ";", ",", ".", "@", "=", ">", "<",
    "!", "~", "?", ":", "+", "-", "*", "/", "&", "|", "^", "%",
];

impl<'a> Lexed<'a> {
    pub fn text(&self, index: usize) -> &'a str {
        let token = self.tokens[index];
        &self.source[token.start as usize..token.end as usize]
    }

    pub fn kind(&self, index: usize) -> TokenKind {
        self.tokens[index].kind
    }

    pub fn leading_trivia(&self, index: usize) -> &[Trivia] {
        let range = &self.leading[index];
        &self.trivia[range.start as usize..range.end as usize]
    }

    pub fn trivia_text(&self, trivia: &Trivia) -> &'a str {
        &self.source[trivia.start as usize..trivia.end as usize]
    }

    pub fn eof(&self) -> usize {
        self.tokens.len() - 1
    }

    pub fn line_of(&self, offset: u32) -> usize {
        self.source[..offset as usize].matches('\n').count() + 1
    }

    pub fn column_of(&self, offset: u32) -> usize {
        let before = &self.source[..offset as usize];
        before.len() - before.rfind('\n').map_or(0, |index| index + 1) + 1
    }

    pub fn adjacent(&self, left: usize, right: usize) -> bool {
        self.tokens[left].end == self.tokens[right].start
    }

    pub fn comments_before(&self, index: usize) -> impl Iterator<Item = &Trivia> {
        self.leading_trivia(index)
            .iter()
            .filter(|trivia| trivia.kind != TriviaKind::Whitespace)
    }
}

pub fn lex(source: &str) -> Lexed<'_> {
    let mut lexer = Lexer {
        bytes: source.as_bytes(),
        source,
        pos: 0,
        tokens: Vec::new(),
        trivia: Vec::new(),
        leading: Vec::new(),
        unterminated: None,
    };

    lexer.run();
    Lexed {
        source,
        tokens: lexer.tokens,
        trivia: lexer.trivia,
        leading: lexer.leading,
        unterminated: lexer.unterminated,
    }
}

struct Lexer<'a> {
    bytes: &'a [u8],
    source: &'a str,
    pos: usize,
    tokens: Vec<Token>,
    trivia: Vec<Trivia>,
    leading: Vec<Range<u32>>,
    unterminated: Option<u32>,
}

impl Lexer<'_> {
    fn run(&mut self) {
        let mut trivia_start = 0;
        loop {
            self.skip_trivia();

            let start = self.pos;
            let kind = if self.pos >= self.bytes.len() {
                TokenKind::Eof
            } else {
                self.token()
            };

            self.leading
                .push(offset(trivia_start)..offset(self.trivia.len()));
            trivia_start = self.trivia.len();
            self.tokens.push(Token {
                kind,
                start: offset(start),
                end: offset(self.pos),
            });

            if kind == TokenKind::Eof {
                break;
            }
        }
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.pos + ahead).copied().unwrap_or(0)
    }

    fn rest(&self) -> &str {
        &self.source[self.pos..]
    }

    fn skip_trivia(&mut self) {
        loop {
            let start = self.pos;
            let kind = match (self.peek(0), self.peek(1)) {
                (b' ' | b'\t' | b'\n' | b'\r' | b'\x0c', _) => {
                    while matches!(self.peek(0), b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') {
                        self.pos += 1;
                    }
                    TriviaKind::Whitespace
                }

                (b'/', b'/') => {
                    while self.pos < self.bytes.len() && self.peek(0) != b'\n' {
                        self.pos += 1;
                    }
                    TriviaKind::LineComment
                }

                (b'/', b'*') => {
                    if let Some(end) = self.rest()[2..].find("*/") {
                        self.pos += end + 4;
                    } else {
                        self.unterminated.get_or_insert(offset(start));
                        self.pos = self.bytes.len();
                    }
                    TriviaKind::BlockComment
                }

                _ => return,
            };

            self.trivia.push(Trivia {
                kind,
                start: offset(start),
                end: offset(self.pos),
            });
        }
    }

    fn token(&mut self) -> TokenKind {
        let first = self.peek(0);

        if first == b'"' {
            return if self.rest().starts_with("\"\"\"") {
                self.text_block()
            } else {
                self.quoted(b'"', TokenKind::StringLit)
            };
        }

        if first == b'\'' {
            return self.quoted(b'\'', TokenKind::CharLit);
        }

        if first.is_ascii_digit() || (first == b'.' && self.peek(1).is_ascii_digit()) {
            return self.number();
        }

        if let Some(ch) = self.rest().chars().next()
            && (is_ident_start(ch) || self.rest().starts_with("\\u"))
        {
            return self.identifier();
        }

        for operator in OPERATORS {
            if self.rest().starts_with(operator) {
                self.pos += operator.len();
                return TokenKind::Op;
            }
        }

        let width = self.rest().chars().next().map_or(1, char::len_utf8);

        self.pos += width;
        TokenKind::Unknown
    }

    fn identifier(&mut self) -> TokenKind {
        let start = self.pos;

        loop {
            if self.rest().starts_with("\\u") {
                self.pos += 2;

                while self.peek(0) == b'u' {
                    self.pos += 1;
                }

                let digits = self
                    .rest()
                    .bytes()
                    .take(4)
                    .take_while(u8::is_ascii_hexdigit)
                    .count();

                self.pos += digits;
                continue;
            }
            match self.rest().chars().next() {
                Some(ch) if is_ident_part(ch) => self.pos += ch.len_utf8(),
                _ => break,
            }
        }
        if KEYWORDS.contains(&&self.source[start..self.pos]) {
            TokenKind::Keyword
        } else {
            TokenKind::Ident
        }
    }

    fn quoted(&mut self, quote: u8, kind: TokenKind) -> TokenKind {
        let start = self.pos;

        self.pos += 1;

        loop {
            match self.peek(0) {
                0 if self.pos >= self.bytes.len() => break,
                b'\n' => break,
                b'\\' => self.skip_escape(),

                byte if byte == quote => {
                    self.pos += 1;
                    return kind;
                }

                _ => self.pos += 1,
            }
        }

        self.pos = self.pos.min(self.bytes.len());
        self.unterminated.get_or_insert(offset(start));
        TokenKind::Unknown
    }

    fn skip_escape(&mut self) {
        self.pos += 1;
        self.pos += self.rest().chars().next().map_or(0, char::len_utf8);
    }

    fn text_block(&mut self) -> TokenKind {
        let start = self.pos;

        self.pos += 3;
        loop {
            if self.pos >= self.bytes.len() {
                self.pos = self.bytes.len();
                self.unterminated.get_or_insert(offset(start));
                return TokenKind::Unknown;
            }

            if self.peek(0) == b'\\' {
                self.skip_escape();
                continue;
            }

            if self.rest().starts_with("\"\"\"") {
                self.pos += 3;

                while self.peek(0) == b'"' {
                    self.pos += 1;
                }

                return TokenKind::TextBlock;
            }

            self.pos += self.rest().chars().next().map_or(1, char::len_utf8);
        }
    }

    fn number(&mut self) -> TokenKind {
        let mut float = false;
        let hex = self.peek(0) == b'0' && matches!(self.peek(1), b'x' | b'X');

        if hex {
            self.pos += 2;
            self.digits(true);

            if self.peek(0) == b'.' {
                float = true;
                self.pos += 1;
                self.digits(true);
            }

            if matches!(self.peek(0), b'p' | b'P') {
                float = true;
                self.exponent();
            }
        } else if self.peek(0) == b'0' && matches!(self.peek(1), b'b' | b'B') {
            self.pos += 2;
            self.digits(false);
        } else {
            self.digits(false);

            if self.peek(0) == b'.' && self.fraction_follows() {
                float = true;
                self.pos += 1;
                self.digits(false);
            }

            if matches!(self.peek(0), b'e' | b'E') {
                float = true;
                self.exponent();
            }
        }

        match self.peek(0) {
            b'l' | b'L' if !float => {
                self.pos += 1;
                TokenKind::IntLit
            }

            b'f' | b'F' | b'd' | b'D' if !hex || float => {
                self.pos += 1;
                TokenKind::FloatLit
            }

            _ if float => TokenKind::FloatLit,
            _ => TokenKind::IntLit,
        }
    }

    fn digits(&mut self, hex: bool) {
        while self.peek(0).is_ascii_digit()
            || self.peek(0) == b'_'
            || (hex && self.peek(0).is_ascii_hexdigit())
        {
            self.pos += 1;
        }
    }

    fn exponent(&mut self) {
        self.pos += 1;

        if matches!(self.peek(0), b'+' | b'-') {
            self.pos += 1;
        }

        self.digits(false);
    }

    fn fraction_follows(&self) -> bool {
        let next = self.peek(1);

        if next.is_ascii_digit() || matches!(next, b'e' | b'E' | b'f' | b'F' | b'd' | b'D') {
            return true;
        }
        next != b'.' && !next.is_ascii_alphabetic() && next != b'_' && next != b'$' && next < 0x80
    }
}

fn offset(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn is_ident_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_' || ch == '$'
}

fn is_ident_part(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<(TokenKind, &str)> {
        let lexed = lex(source);
        (0..lexed.eof())
            .map(|index| (lexed.kind(index), lexed.text(index)))
            .collect()
    }

    #[test]
    fn literals_lex_whole() {
        assert_eq!(
            kinds("0x1F_FFL 1_000 3.14f .5 1e-3 0x1.8p3 07 'a' '\\'' \"s\\\"t\""),
            vec![
                (TokenKind::IntLit, "0x1F_FFL"),
                (TokenKind::IntLit, "1_000"),
                (TokenKind::FloatLit, "3.14f"),
                (TokenKind::FloatLit, ".5"),
                (TokenKind::FloatLit, "1e-3"),
                (TokenKind::FloatLit, "0x1.8p3"),
                (TokenKind::IntLit, "07"),
                (TokenKind::CharLit, "'a'"),
                (TokenKind::CharLit, "'\\''"),
                (TokenKind::StringLit, "\"s\\\"t\""),
            ]
        );
    }

    #[test]
    fn text_blocks_keep_their_body() {
        let source = "String s = \"\"\"\n  a \\\"\"\" b\n  \"\"\";";
        let tokens = kinds(source);

        assert_eq!(
            tokens[3],
            (TokenKind::TextBlock, "\"\"\"\n  a \\\"\"\" b\n  \"\"\"")
        );
    }

    #[test]
    fn escapes_before_multibyte_characters_and_at_the_end_stay_in_bounds() {
        for source in ["\"\\é\"", "\"\"\"\n\\é\"\"\"", "\"\"\"\n\\", "'\\"] {
            let lexed = lex(source);

            assert!(lexed.tokens.iter().all(|token| {
                source
                    .get(token.start as usize..token.end as usize)
                    .is_some()
            }));
        }
    }

    #[test]
    fn closing_generics_stay_single() {
        assert_eq!(
            kinds("a>>=b")
                .iter()
                .map(|(_, text)| *text)
                .collect::<Vec<_>>(),
            vec!["a", ">", ">", "=", "b"]
        );
    }

    #[test]
    fn trivia_is_kept_between_tokens() {
        let lexed = lex("a /* x */ // y\n b");
        let comments: Vec<_> = lexed
            .comments_before(1)
            .map(|trivia| lexed.trivia_text(trivia))
            .collect();

        assert_eq!(comments, vec!["/* x */", "// y"]);
    }

    #[test]
    fn fractions_need_a_digit_or_suffix() {
        assert_eq!(
            kinds("a.b 1.f 2.")
                .iter()
                .map(|(_, text)| *text)
                .collect::<Vec<_>>(),
            vec!["a", ".", "b", "1.f", "2."]
        );
    }

    #[test]
    fn unterminated_literals_are_flagged() {
        assert!(lex("\"abc\nx").unterminated.is_some());
        assert!(lex("/* abc").unterminated.is_some());
        assert!(lex("\"\"\" abc").unterminated.is_some());
    }

    #[test]
    fn unicode_escapes_take_only_leading_hex_digits() {
        assert_eq!(
            kinds("\\u<<5"),
            vec![
                (TokenKind::Ident, "\\u"),
                (TokenKind::Op, "<<"),
                (TokenKind::IntLit, "5"),
            ]
        );
        assert_eq!(kinds("\\u\u{e9}5"), vec![(TokenKind::Ident, "\\u\u{e9}5")]);
        assert_eq!(kinds("a\\u00e9b"), vec![(TokenKind::Ident, "a\\u00e9b")]);
    }

    #[test]
    fn source_is_reconstructible() {
        let source = "class A { /* c */ int x = 1; } // end\n";
        let lexed = lex(source);
        let mut rebuilt = String::new();

        for index in 0..lexed.tokens.len() {
            for trivia in lexed.leading_trivia(index) {
                rebuilt.push_str(lexed.trivia_text(trivia));
            }

            rebuilt.push_str(lexed.text(index));
        }

        assert_eq!(rebuilt, source);
    }
}
