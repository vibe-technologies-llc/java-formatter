mod decl;
mod expr;
mod stmt;
mod types;

use std::{collections::HashSet, panic::Location};

use super::{
    lexer::{Lexed, TokenKind},
    syntax::{Child, Node, NodeKind},
};

const MAX_DEPTH: usize = 160;
const TOO_DEEP: &str = "less deeply nested code";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub token: usize,
    pub expected: &'static str,
}

pub fn parse(lexed: &Lexed<'_>) -> Result<Node, ParseError> {
    let mut parser = Parser {
        lexed,
        pos: 0,
        error: None,
        depth: 0,
        no_lambda: false,
        failed: HashSet::new(),
        too_deep: None,
    };

    let unit = parser.compilation_unit();
    match parser.error {
        Some(error) => Err(error),
        None => Ok(unit),
    }
}

type Children = Vec<Child>;

type Attempt = (&'static Location<'static>, usize, bool);

struct Parser<'a, 'src> {
    lexed: &'a Lexed<'src>,
    pos: usize,
    error: Option<ParseError>,
    depth: usize,
    no_lambda: bool,
    failed: HashSet<Attempt>,
    too_deep: Option<usize>,
}

impl<'src> Parser<'_, 'src> {
    fn index(&self, ahead: usize) -> usize {
        (self.pos + ahead).min(self.lexed.eof())
    }

    fn kind_at(&self, ahead: usize) -> TokenKind {
        self.lexed.kind(self.index(ahead))
    }

    fn text_at(&self, ahead: usize) -> &'src str {
        self.lexed.text(self.index(ahead))
    }

    fn ok(&self) -> bool {
        self.error.is_none()
    }

    fn at_eof(&self) -> bool {
        self.kind_at(0) == TokenKind::Eof
    }

    fn at(&self, text: &str) -> bool {
        self.nth(0, text)
    }

    fn nth(&self, ahead: usize, text: &str) -> bool {
        self.ok()
            && self.text_at(ahead) == text
            && matches!(
                self.kind_at(ahead),
                TokenKind::Op | TokenKind::Keyword | TokenKind::Ident
            )
    }

    fn at_ident(&self) -> bool {
        self.nth_ident(0)
    }

    fn nth_ident(&self, ahead: usize) -> bool {
        self.ok() && self.kind_at(ahead) == TokenKind::Ident
    }

    fn at_contextual(&self, word: &str) -> bool {
        self.at_ident() && self.text_at(0) == word
    }

    fn adjacent(&self, ahead: usize) -> bool {
        let left = self.index(ahead);
        let right = self.index(ahead + 1);
        left != right && self.lexed.adjacent(left, right)
    }

    fn bump(&mut self, children: &mut Children) {
        if self.pos < self.lexed.eof() {
            children.push(Child::Token(self.pos));
            self.pos += 1;
        }
    }

    fn bump_n(&mut self, count: usize, children: &mut Children) {
        for _ in 0..count {
            self.bump(children);
        }
    }

    fn eat(&mut self, text: &str, children: &mut Children) -> bool {
        if self.at(text) {
            self.bump(children);
            true
        } else {
            false
        }
    }

    fn expect(&mut self, text: &'static str, children: &mut Children) -> bool {
        if self.eat(text, children) {
            true
        } else {
            self.fail(text);
            false
        }
    }

    fn expect_ident(&mut self, children: &mut Children) {
        if self.at_ident() {
            self.bump(children);
        } else {
            self.fail("an identifier");
        }
    }

    fn fail(&mut self, expected: &'static str) {
        if self.error.is_none() {
            self.error = Some(ParseError {
                token: self.pos,
                expected,
            });
        }
    }

    #[track_caller]
    fn speculate<T>(&mut self, attempt: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        let key: Attempt = (Location::caller(), self.pos, self.no_lambda);

        if self.failed.contains(&key) {
            return None;
        }

        let pos = self.pos;
        let error = self.error;
        let no_lambda = self.no_lambda;
        let depth = self.depth;
        let result = attempt(self);

        if let Some(token) = self.too_deep {
            self.error = Some(ParseError {
                token,
                expected: TOO_DEEP,
            });
            return None;
        }
        if result.is_some() && self.error == error {
            return result;
        }
        self.pos = pos;
        self.error = error;
        self.no_lambda = no_lambda;
        self.depth = depth;
        self.failed.insert(key);
        None
    }

    #[track_caller]
    fn lookahead<T>(&mut self, attempt: impl FnOnce(&mut Self) -> Option<T>) -> bool {
        let pos = self.pos;
        let found = self.speculate(attempt).is_some();

        self.pos = pos;
        found
    }

    fn enter(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.too_deep.get_or_insert(self.pos);
            self.fail(TOO_DEEP);
            false
        } else {
            true
        }
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn progress_guard(&mut self, before: usize, expected: &'static str) {
        if self.pos == before && self.ok() {
            self.fail(expected);
        }
    }

    fn compilation_unit(&mut self) -> Node {
        let mut children = Vec::new();

        while self.ok() && !self.at_eof() {
            let before = self.pos;
            let node = if self.at("import") {
                self.import_decl()
            } else if let Some(node) = self.package_decl() {
                node
            } else if let Some(node) = self.module_decl() {
                node
            } else {
                self.member()
            };

            children.push(Child::Node(node));
            self.progress_guard(before, "a declaration");
        }

        if self.pos < self.lexed.eof() {
            let mut rest = Vec::new();

            while self.pos < self.lexed.eof() {
                self.bump(&mut rest);
            }
            children.push(Child::Node(Node::new(NodeKind::Error, rest)));
        }
        children.push(Child::Token(self.lexed.eof()));
        Node::new(NodeKind::CompilationUnit, children)
    }

    fn qualified_name(&mut self, children: &mut Children) {
        self.expect_ident(children);
        while self.at(".") && self.nth_ident(1) {
            self.bump_n(2, children);
        }
    }

    fn import_decl(&mut self) -> Node {
        let mut children = Vec::new();

        self.bump(&mut children);
        if self.at("static") || self.at_contextual("module") && self.nth_ident(1) {
            self.bump(&mut children);
        }
        self.qualified_name(&mut children);
        if self.at(".") && self.nth(1, "*") {
            self.bump_n(2, &mut children);
        }
        self.expect(";", &mut children);
        Node::new(NodeKind::ImportDecl, children)
    }

    fn package_decl(&mut self) -> Option<Node> {
        if !self.at("package") && !self.at("@") {
            return None;
        }
        self.speculate(|parser| {
            let modifiers = parser.modifiers();

            if !parser.at("package") {
                return None;
            }

            let mut children = vec![Child::Node(modifiers)];

            parser.bump(&mut children);
            parser.qualified_name(&mut children);
            parser.expect(";", &mut children);
            Some(Node::new(NodeKind::PackageDecl, children))
        })
    }

    fn module_decl(&mut self) -> Option<Node> {
        let starts = |parser: &Self| {
            (parser.at_contextual("open") && parser.nth(1, "module"))
                || (parser.at_contextual("module")
                    && parser.nth_ident(1)
                    && (parser.nth(2, ".") || parser.nth(2, "{")))
        };

        if !starts(self) && !self.at("@") {
            return None;
        }
        self.speculate(|parser| {
            let modifiers = parser.modifiers();

            if !starts(parser) {
                return None;
            }

            let mut children = vec![Child::Node(modifiers)];

            if parser.at_contextual("open") {
                parser.bump(&mut children);
            }
            parser.bump(&mut children);
            parser.qualified_name(&mut children);
            children.push(Child::Node(parser.module_body()));
            Some(Node::new(NodeKind::ModuleDecl, children))
        })
    }

    fn module_body(&mut self) -> Node {
        let mut children = Vec::new();

        self.expect("{", &mut children);
        while self.ok() && !self.at("}") && !self.at_eof() {
            let mut directive = Vec::new();

            while self.ok() && !self.at(";") && !self.at("}") && !self.at_eof() {
                if self.at("@") {
                    directive.push(Child::Node(self.annotation()));
                } else {
                    self.bump(&mut directive);
                }
            }
            self.expect(";", &mut directive);
            children.push(Child::Node(Node::new(NodeKind::ModuleDirective, directive)));
        }
        self.expect("}", &mut children);
        Node::new(NodeKind::ModuleBody, children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::java::lexer::lex;

    fn parses(source: &str) {
        let lexed = lex(source);
        let tree = parse(&lexed).unwrap_or_else(|error| {
            panic!(
                "{source}\nfailed at `{}` expecting {}",
                lexed.text(error.token),
                error.expected
            )
        });

        assert_eq!(tree.tokens(), (0..lexed.tokens.len()).collect::<Vec<_>>());
    }

    fn fails(source: &str) {
        assert!(parse(&lex(source)).is_err(), "{source}");
    }

    #[test]
    fn modern_declarations_parse() {
        parses(
            "package a.b;\nimport java.util.*;\nimport static java.lang.Math.max;\nimport module java.base;\n",
        );
        parses(
            "public sealed interface Shape permits Circle, Square {}\nrecord Circle(double r) implements Shape {}\nnon-sealed class Square implements Shape {}",
        );
        parses(
            "record Point<T>(T x, @Nullable T y) { Point { Objects.requireNonNull(x); } static int f() { return 1; } }",
        );
        parses("enum Color { RED(1) { void f() {} }, GREEN, ; Color() {} Color(int x) {} }");
        parses("@interface Ann { String value() default \"x\"; int[] n() default {1, 2}; }");
        parses(
            "open module com.example { requires transitive java.sql; exports a.b to c.d; provides X with Y; }",
        );
        parses("void main() { IO.println(\"hi\"); }");
        parses(
            "class A<T extends Comparable<? super T> & Serializable> { <R> R map(Function<? super T, ? extends R> f) throws IOException, E { return null; } }",
        );
        parses("class A { int a[], b = 1; void f(String @NonNull ... xs) {} A(A this) {} }");
    }

    #[test]
    fn statements_parse() {
        parses(
            "class A { void f() { int x = 1, y[] = {1}; var list = new ArrayList<String>(); final var z = 2; label: for (int i = 0, j = 1; i < 10; i++, j--) { continue label; } for (var s : list) {} } }",
        );
        parses(
            "class A { void f() { try (var in = open(); out) { } catch (IOException | RuntimeException e) { } finally { } do x++; while (x < 3); synchronized (this) { } assert x > 0 : \"m\"; } }",
        );
        parses(
            "class A { int f(Object o) { return switch (o) { case Integer i when i > 0 -> i; case String s -> { yield s.length(); } case Point(var x, _) -> x; case null, default -> throw new IllegalStateException(); }; } }",
        );
        parses(
            "class A { void f(int x) { switch (x) { case 1: case 2: g(); break; default: h(); } switch (c) { case RED, GREEN -> {} } } }",
        );
        parses(
            "class A { void f() { class Local {} record R(int a) {} interface I {} enum E { A } } }",
        );
    }

    #[test]
    fn expressions_parse() {
        parses(
            "class A { Object o = (Runnable) () -> {}; int a = (int) -x + (y) - z; boolean b = o instanceof String s && s.isEmpty(); }",
        );
        parses(
            "class A { Object o = List.<String>of().stream().map(String::length).toArray(Integer[]::new); }",
        );
        parses(
            "class A { Object o = new int[] {1, 2}; Object p = new int[3][]; Class<?> c = int[].class; Object q = outer.new Inner<>(1) {}; }",
        );
        parses("class A { int x = a >>> 2 >> 1; { x >>>= 1; x >>= 2; b = x >= 3 ? y : z -> z; } }");
        parses(
            "class A { Object o = Map.Entry::getKey; Object p = ArrayList<String>::new; Object q = super::toString; Object r = A.this.x; }",
        );
        parses(
            "class A { String s = \"\"\"\n    text\n    \"\"\"; char c = '\\u0041'; long l = 0xFFL; }",
        );
        parses(
            "class A { boolean f(Object o) { return o instanceof Point(int x, int y) && x > y; } }",
        );
    }

    #[test]
    fn nested_speculation_stays_linear() {
        let source = format!(
            "class A {{ Object o = {}x{}; }}",
            "(@x(".repeat(60),
            "))".repeat(60)
        );
        let started = std::time::Instant::now();

        let _ = parse(&lex(&source));

        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn malformed_input_fails_cleanly() {
        fails("class A {");
        fails("class A { void f() { int x = ; } }");
        fails("class { }");
        fails("class A { int x = ");
        fails(&"@a((".repeat(200));
        fails(&format!(
            "class A {{ int x = {}1{}; }}",
            "(".repeat(500),
            ")".repeat(500)
        ));
    }
}
