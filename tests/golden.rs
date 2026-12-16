#[path = "support/fixtures.rs"]
mod fixtures;

use std::{env, fs};

use java_formatter::{FileKind, format_file};
use similar::TextDiff;

use crate::fixtures::{fixtures, style_for, tests_dir};

fn updating() -> bool {
    env::var_os("UPDATE_EXPECT").is_some_and(|value| value == "1")
}

fn diff(expected: &str, actual: &str) -> String {
    TextDiff::from_lines(expected, actual)
        .unified_diff()
        .header("expected", "actual")
        .to_string()
}

fn check_suite(suite: &str) {
    let fixture_root = tests_dir().join("fixtures");
    let expected_root = tests_dir().join("expected");
    let paths = fixtures(suite);
    let mut failures = Vec::new();

    assert!(
        !paths.is_empty(),
        "no fixtures under tests/fixtures/{suite}"
    );

    for fixture in paths {
        let relative = fixture
            .strip_prefix(&fixture_root)
            .expect("fixtures live under the fixture root");
        let expected_path = expected_root.join(relative);
        let kind = FileKind::detect(&fixture).expect("only known kinds are collected");
        let style = style_for(&fixture);
        let source = fs::read_to_string(&fixture).expect("fixtures are UTF-8");

        let formatted = match format_file(kind, &source, &style, &fixture) {
            Ok(formatted) => formatted,

            Err(error) => {
                failures.push(format!("{}: {error}", relative.display()));
                continue;
            }
        };

        if updating() {
            let parent = expected_path
                .parent()
                .expect("expected files have a parent");

            fs::create_dir_all(parent).expect("the expected tree is writable");
            fs::write(&expected_path, &formatted).expect("the expected file is writable");
        }

        let Ok(expected) = fs::read_to_string(&expected_path) else {
            failures.push(format!(
                "{}: missing {}; run with UPDATE_EXPECT=1",
                relative.display(),
                expected_path.display()
            ));
            continue;
        };

        if formatted != expected {
            failures.push(format!(
                "{} differs from its expected output:\n{}",
                relative.display(),
                diff(&expected, &formatted)
            ));
        }

        match format_file(kind, &expected, &style, &fixture) {
            Ok(again) if again == expected => {}
            Ok(again) => failures.push(format!(
                "{} is not idempotent:\n{}",
                relative.display(),
                diff(&expected, &again)
            )),
            Err(error) => failures.push(format!(
                "{}: the expected output does not format: {error}",
                relative.display()
            )),
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn java_fixtures_match_their_expected_output() {
    check_suite("java");
}

#[test]
fn encoding_fixtures_match_their_expected_output() {
    check_suite("encoding");
}

#[test]
fn gradle_fixtures_match_their_expected_output() {
    check_suite("gradle");
}

#[test]
fn maven_fixtures_match_their_expected_output() {
    check_suite("maven");
}
