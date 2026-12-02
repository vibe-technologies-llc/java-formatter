#![no_main]

use java_formatter::java::{lexer::lex, parser::parse};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|source: &str| {
    let lexed = lex(source);
    let mut rebuilt = String::with_capacity(source.len());
    for (index, token) in lexed.tokens.iter().enumerate() {
        for trivia in lexed.leading_trivia(index) {
            rebuilt.push_str(lexed.trivia_text(trivia));
        }
        rebuilt.push_str(&source[token.start as usize..token.end as usize]);
    }
    assert_eq!(rebuilt, source, "lexing lost or reordered bytes");

    let _ = parse(&lexed);
});
