---
paths:
  - "src/java/lexer.rs"
  - "src/java/syntax.rs"
  - "src/java/parser/**"
---

# Java syntax

- **Lexer.** The lexer is hand-written and lossless. Whitespace and comments become trivia, attached as leading trivia of the following token. `lexed.leading[i]` is the trivia range before token `i`, and the final EOF token carries the trailing trivia.
  - `>` is always one token. The parser composes `>>`, `>>>`, `>=`, `>>=` and `>>>=` from adjacent tokens (`Lexed::adjacent`), so generic closers need no lexer feedback.
  - Text blocks, char and string escapes, numeric forms (`_`, hex, binary, octal, exponents, suffixes) and Unicode escapes are lexed directly.
  - An unterminated literal or comment is recorded in `unterminated`. `java::format` turns it into `Error::UnterminatedLiteral` before parsing.
- **CST.** `syntax::Node { kind, children }` holds `Child::Node` or `Child::Token(index)`. Tokens are indices into `lexed.tokens`. There are no positions or strings in the tree. `tokens()` and `walk()` are iterative, so deep trees do not overflow the stack.
- **Parser.** Recursive descent with lookahead and speculation for casts, lambdas, generic method calls and local-variable versus expression statements.
  - Contextual keywords (`record`, `sealed`, `non-sealed`, `permits`, `yield`, `var`, `when`, module words) are recognised by position, not by the lexer.
  - Binary expressions are flat chains per precedence level, not nested pairs. That keeps depth low and lets the printer break a chain at every operator.
  - **Speculation is memoised.** `speculate` is `#[track_caller]`. It records each failed attempt by its call site, token position and `no_lambda` in `failed`, and a repeat returns at once.
    - Without the memo, nested `(@x(` input backtracks exponentially. A 333-byte fuzz input took 140 s to parse; `nested_speculation_stays_linear` covers it.
    - The key is sound only because a speculation closure captures nothing, so its result depends on nothing outside the key. Keep it that way.
  - **`MAX_DEPTH`** (160) bounds nesting. Deeper input is a `JavaSyntax` error, not a stack overflow. Exceeding it is fatal even inside a speculation (`too_deep`), so depth never changes a memoised outcome. The CLI also runs on 256 MiB stacks.
  - `no_lambda` suppresses lambda parsing in `case` labels and guards, where `->` belongs to the switch.
  - **Block-level modifiers** are checked (`restrict_modifiers`): a local variable takes only `final` and annotations, and a local type only `abstract`, `final`, `static`, `strictfp` and annotations. A statement may start with one of those words only, so accepting `static public` would let `java.sort-modifiers` move `public` to the front and make the output unparsable.
  - **Trailing commas** are rejected (`list_comma`) where Java forbids them: arguments, parameters, lambda parameters, record components and patterns, type parameters and arguments, and annotation arguments. Array initialisers, annotation element arrays and enum constants keep accepting them. An accepted trailing comma would be dropped by the printer and turn into an `UnsafeFormat`.
  - **Recovery** (`parse_recovering`, `Recovery::On`, behind `--allow-errors`). The statement loops of blocks and switch groups, the member loop of class bodies and the top-level loop go through `item_or_error`. When an item fails outside any speculation, the parser rewinds to the item's start and restores `no_lambda` and depth. It then skips to a sync point and wraps the skipped tokens in an `Error` node:
    - a `;` outside braces
    - the `}` that closes a brace group opened in the item, unless `)`, `,`, `.` or `]` follows, plus a `;` right after it
    - an unmatched `}`, which is left for the enclosing block, or taken alone when nothing else was skipped

    Parentheses are not counted, so `foo(x + ;` ends at its `;`. A `speculate` started after an error fails at once and records nothing, so recovery never meets a poisoned memo. Nesting too deeply stays fatal.
- **Corpus.** The parser handles all 15,403 files of the JDK 25 `src.zip` and all of MCP-Reborn. Any change to the parser is re-swept with `cargo xtask corpus`.
