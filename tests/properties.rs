#[path = "support/java_gen.rs"]
mod java_gen;
#[path = "support/packages.rs"]
mod packages;
#[path = "support/profiles.rs"]
mod profiles;

use std::{env, path::Path};

use java_formatter::{
    Context, LineRange, LineSet, Style,
    config::{Layer, Resolved},
    java::{self, lexer::lex, parser::parse},
};
use proptest::prelude::*;

const DEFAULT_CASES: u32 = 256;
const PATH: &str = "Generated.java";
const WILDCARD_IMPORTS: [&str; 18] = [
    "java.util.*",
    "java.awt.*",
    "java.sql.*",
    "lib.a.*",
    "missing.*",
    "java.util.List",
    "java.util.Map",
    "java.util.Date",
    "java.util.ArrayList",
    "java.awt.Color",
    "java.awt.Point",
    "java.sql.Time",
    "lib.a.Alpha",
    "lib.a.Beta",
    "static java.lang.Math.max",
    "static java.util.Collections.*",
    "static lib.a.Statics.*",
    "static lib.b.Orphan.*",
];
const TYPE_NAMES: [&str; 12] = [
    "List",
    "Map",
    "Set",
    "Date",
    "ArrayList",
    "Color",
    "Point",
    "Time",
    "Alpha",
    "Beta",
    "Hidden",
    "String",
];
const INDICES: [&str; 6] = ["0", "1", "2", "3", "4", "5"];
const NEIGHBOUR: &str = "package generated;\npublic class Color {}\n";

fn wildcard_unit() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(
            (prop::sample::select(&WILDCARD_IMPORTS[..]), 0u8..6),
            0..8,
        ),
        prop::collection::vec(prop::sample::select(&TYPE_NAMES[..]), 0..INDICES.len()),
        prop::option::of(prop::sample::select(&TYPE_NAMES[..])),
        prop::option::of(prop::sample::select(&TYPE_NAMES[..])),
    )
        .prop_map(|(imports, fields, nested, linked)| {
            let imports: String = imports
                .iter()
                .map(|(import, shape)| match shape {
                    0 => format!("import {import}; // why\n"),
                    1 => format!("\nimport {import};\n"),
                    _ => format!("import {import};\n"),
                })
                .collect();
            let fields: String = fields
                .iter()
                .enumerate()
                .flat_map(|(index, name)| ["    ", name, " field", INDICES[index], ";\n"])
                .collect();
            let nested = nested.map_or_else(String::new, |name| format!("    class {name} {{}}\n"));
            let linked = linked.map_or_else(String::new, |name| format!("/** See {{@link {name}}}. */\n"));

            format!("package generated;\n\n{imports}\n{linked}public class Generated {{\n{fields}{nested}}}\n")
        })
}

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

fn line_set() -> impl Strategy<Value = LineSet> {
    prop::collection::vec((1usize..60, 0usize..8), 0..4).prop_map(|ranges| {
        LineSet::new(ranges.into_iter().map(|(start, length)| {
            LineRange::new(start, start + length).expect("generated ranges are ordered")
        }))
    })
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
    fn formatting_ranges_then_the_whole_file_matches_formatting_the_whole_file(
        source in java_gen::compilation_unit(),
        lines in line_set(),
        index in 0usize..16,
    ) {
        let (name, style) = profile(index);
        let path = Path::new(PATH);
        let context = Context { lines: Some(&lines), ..Context::default() };

        let partial = java::format_with(&source, &style, path, &context);
        prop_assert!(partial.is_ok(), "profile {}, lines {:?}: {:?}\n{}", name, lines, partial.err(), source);
        let partial = partial.unwrap_or_default();

        if !lines.overlaps(1, source.lines().count()) {
            prop_assert_eq!(&partial, &source, "profile {}: no line was selected", name);
        }

        let whole = java::format(&source, &style, path).unwrap_or_default();
        let after = java::format(&partial, &style, path);
        prop_assert!(after.is_ok(), "profile {}: {:?}\n{}", name, after.err(), partial);
        prop_assert_eq!(
            after.unwrap_or_default(),
            whole,
            "profile {}, lines {:?}, partial output:\n{}",
            name,
            lines,
            partial
        );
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

    #[test]
    fn wildcard_rewrites_are_safe_and_idempotent(
        source in wildcard_unit(),
        neighbour in any::<bool>(),
        mode in prop::sample::select(&["expand", "collapse"][..]),
        threshold in 1usize..4,
        sort in any::<bool>(),
    ) {
        let mut sources = vec![source.as_str()];
        if neighbour {
            sources.push(NEIGHBOUR);
        }
        let packages = packages::universe(&sources);
        let threshold = threshold.to_string();
        let style = Style::with_settings(
            "wildcards",
            [
                ("java.wildcard-imports", mode),
                ("java.wildcard-threshold", threshold.as_str()),
                ("java.sort-imports", if sort { "true" } else { "false" }),
            ],
        )
        .expect("valid settings");
        let context = Context { packages: Some(&packages), ..Context::default() };
        let path = Path::new(PATH);
        let once = java::format_with(&source, &style, path, &context);
        prop_assert!(once.is_ok(), "{} {}: {:?}\n{}", mode, threshold, once.err(), source);
        let once = once.unwrap_or_default();
        let twice = java::format_with(&once, &style, path, &context);
        prop_assert!(twice.is_ok(), "{}: second pass {:?}\n{}", mode, twice.err(), once);
        prop_assert_eq!(twice.unwrap_or_default(), once, "{} {} is not idempotent:\n{}", mode, threshold, source);
    }

    #[test]
    fn wildcard_rewrites_by_ranges_then_the_whole_file_match_the_whole_file(
        source in wildcard_unit(),
        lines in line_set(),
        mode in prop::sample::select(&["expand", "collapse"][..]),
        threshold in 1usize..4,
    ) {
        let packages = packages::universe(&[source.as_str()]);
        let threshold = threshold.to_string();
        let style = Style::with_settings(
            "wildcards",
            [("java.wildcard-imports", mode), ("java.wildcard-threshold", threshold.as_str())],
        )
        .expect("valid settings");
        let context = Context { packages: Some(&packages), ..Context::default() };
        let ranged = Context { lines: Some(&lines), ..context };
        let path = Path::new(PATH);

        let partial = java::format_with(&source, &style, path, &ranged);
        prop_assert!(partial.is_ok(), "{} {}, lines {:?}: {:?}\n{}", mode, threshold, lines, partial.err(), source);
        let partial = partial.unwrap_or_default();

        let whole = java::format_with(&source, &style, path, &context).unwrap_or_default();
        let after = java::format_with(&partial, &style, path, &context);
        prop_assert!(after.is_ok(), "{}: {:?}\n{}", mode, after.err(), partial);
        prop_assert_eq!(after.unwrap_or_default(), whole, "{} {}, lines {:?}, partial output:\n{}", mode, threshold, lines, partial);
    }
}
