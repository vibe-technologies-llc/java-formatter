#![no_main]

#[path = "../../tests/support/profiles.rs"]
mod profiles;

use std::{path::Path, sync::LazyLock};

use java_formatter::{Error, Style, java};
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

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    let Ok(source) = std::str::from_utf8(rest) else {
        return;
    };
    let (name, style) = &STYLES[usize::from(selector) % STYLES.len()];
    let path = Path::new("Fuzz.java");

    let once = match java::format(source, style, path) {
        Ok(once) => once,
        Err(error @ Error::UnsafeFormat { .. }) => panic!("profile {name}: {error}"),
        Err(_) => return,
    };
    let twice = java::format(&once, style, path).unwrap_or_else(|error| {
        panic!("profile {name}: the formatted output no longer formats: {error}")
    });
    assert_eq!(twice, once, "profile {name}: formatting is not idempotent");
});
