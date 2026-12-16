#![no_main]

#[path = "../../tests/support/packages.rs"]
mod packages;
#[path = "../../tests/support/profiles.rs"]
mod profiles;

use std::{path::Path, sync::LazyLock};

use java_formatter::{Context, Error, LineRange, LineSet, Style, java};
use libfuzzer_sys::fuzz_target;

static STYLES: LazyLock<Vec<(&str, Style)>> = LazyLock::new(|| {
    profiles::PROFILES
        .iter()
        .map(|(name, settings)| {
            let style =
                Style::with_settings(name, settings.iter().copied()).expect("profiles are valid");
            (*name, style)
        })
        .collect()
});

static WILDCARD_STYLES: LazyLock<Vec<(&str, Style)>> = LazyLock::new(|| {
    [
        ("expand", [("java.wildcard-imports", "expand")].as_slice()),
        (
            "collapse",
            [
                ("java.wildcard-imports", "collapse"),
                ("java.wildcard-threshold", "2"),
            ]
            .as_slice(),
        ),
    ]
    .into_iter()
    .map(|(name, settings)| {
        let style = Style::with_settings(name, settings.iter().copied())
            .expect("wildcard styles are valid");
        (name, style)
    })
    .collect()
});

fn check(name: &str, source: &str, style: &Style, context: &Context<'_>) {
    let path = Path::new("Fuzz.java");
    let once = match java::format_with(source, style, path, context) {
        Ok(once) => once,

        Err(error @ Error::UnsafeFormat { .. }) => {
            panic!("{name}, allow-errors {}: {error}", context.allow_errors)
        }

        Err(_) => return,
    };

    let twice = java::format_with(&once, style, path, context).unwrap_or_else(|error| {
        panic!(
            "{name}, allow-errors {}: the formatted output no longer formats: {error}",
            context.allow_errors
        )
    });

    assert_eq!(
        twice, once,
        "{name}, allow-errors {}: formatting is not idempotent",
        context.allow_errors
    );
}

fn check_range(name: &str, source: &str, style: &Style, context: &Context<'_>, line: usize) {
    let path = Path::new("Fuzz.java");
    let Ok(whole) = java::format_with(source, style, path, context) else {
        return;
    };

    let lines = LineSet::new([LineRange::new(line, line).expect("lines count from 1")]);
    let ranged = Context {
        lines: Some(&lines),
        ..*context
    };
    let allow_errors = context.allow_errors;

    let partial = java::format_with(source, style, path, &ranged).unwrap_or_else(|error| {
        panic!("{name}, allow-errors {allow_errors}, line {line}: {error}")
    });
    let after = java::format_with(&partial, style, path, context).unwrap_or_else(|error| {
        panic!("{name}, allow-errors {allow_errors}, line {line}: the output no longer formats: {error}")
    });

    assert_eq!(
        after, whole,
        "{name}, allow-errors {allow_errors}, line {line}: formatting by lines and then whole differs"
    );
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    let Ok(source) = std::str::from_utf8(rest) else {
        return;
    };
    let (name, style) = &STYLES[usize::from(selector) % STYLES.len()];
    let (wildcards, wildcard_style) =
        &WILDCARD_STYLES[usize::from(selector) % WILDCARD_STYLES.len()];
    let universe = packages::universe(&[source]);

    for allow_errors in [false, true] {
        let context = Context {
            allow_errors,
            ..Context::default()
        };
        let with_packages = Context {
            packages: Some(&universe),
            ..context
        };

        check(&format!("profile {name}"), source, style, &context);
        check(
            &format!("wildcards {wildcards}"),
            source,
            wildcard_style,
            &with_packages,
        );

        let line = usize::from(selector) / STYLES.len() % source.lines().count().max(1) + 1;

        check_range(&format!("profile {name}"), source, style, &context, line);
    }
});
