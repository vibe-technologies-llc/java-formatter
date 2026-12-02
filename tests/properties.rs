#[path = "support/java_gen.rs"]
mod java_gen;
#[path = "support/profiles.rs"]
mod profiles;

use std::{env, path::Path};

use java_formatter::{
    Style,
    config::{Layer, Resolved},
    java::{self, lexer::lex, parser::parse},
};
use proptest::prelude::*;

const DEFAULT_CASES: u32 = 256;
const PATH: &str = "Generated.java";

fn cases() -> u32 {
    env::var("JAVA_FORMATTER_PROPTEST_CASES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_CASES)
}

fn profile(index: usize) -> (&'static str, Style) {
    let (name, settings) = profiles::PROFILES[index % profiles::PROFILES.len()];

    let style = Style::with_settings(name, settings.iter().copied()).expect("profiles are valid");
    (name, style)
}

fn without_blank_lines(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases()))]

    #[test]
    fn lexing_is_lossless(source in java_gen::compilation_unit()) {
        let lexed = lex(&source);
        let mut rebuilt = String::new();
        for (index, token) in lexed.tokens.iter().enumerate() {
            for trivia in lexed.leading_trivia(index) {
                rebuilt.push_str(lexed.trivia_text(trivia));
            }
            rebuilt.push_str(&source[token.start as usize..token.end as usize]);
        }
        prop_assert_eq!(rebuilt, source.clone());
        prop_assert!(parse(&lexed).is_ok(), "generated source does not parse:\n{}", source);
    }

    #[test]
    fn formatting_is_safe_and_idempotent(source in java_gen::compilation_unit(), index in 0usize..16) {
        let (name, style) = profile(index);
        let path = Path::new(PATH);
        let once = java::format(&source, &style, path);
        prop_assert!(once.is_ok(), "profile {}: {:?}\n{}", name, once.err(), source);
        let once = once.unwrap_or_default();
        let twice = java::format(&once, &style, path);
        prop_assert!(twice.is_ok(), "profile {}: second pass {:?}\n{}", name, twice.err(), once);
        prop_assert_eq!(twice.unwrap_or_default(), once, "profile {} is not idempotent", name);
    }

    #[test]
    fn paragraphs_only_add_blank_lines(source in java_gen::compilation_unit()) {
        let path = Path::new(PATH);
        let with = Style::default();
        let without = Style::with_settings("test", [("java.paragraphs", "false")]).expect("valid setting");
        let with = java::format(&source, &with, path);
        let without = java::format(&source, &without, path);
        prop_assert!(with.is_ok() && without.is_ok());
        prop_assert_eq!(
            without_blank_lines(&with.unwrap_or_default()),
            without_blank_lines(&without.unwrap_or_default())
        );
    }

    #[test]
    fn the_last_layer_to_set_a_key_wins(widths in prop::collection::vec(prop::option::of(20u32..200), 1..6)) {
        let mut resolved = Resolved::defaults();
        let mut expected = Style::default().max_width;
        for (index, width) in widths.iter().enumerate() {
            let mut layer = Layer::new(format!("layer {index}"));
            if let Some(width) = width {
                layer.set("max-width", &width.to_string()).expect("a valid width");
                expected = *width as usize;
            }
            resolved.apply(&layer);
        }
        prop_assert_eq!(Style::from_values(&resolved.values).max_width, expected);
    }
}
