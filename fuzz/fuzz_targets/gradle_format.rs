#![no_main]

use std::path::Path;

use java_formatter::{FileKind, Style, config::GradleStyle, format_file};
use libfuzzer_sys::fuzz_target;

const KINDS: [(FileKind, &str); 4] = [
    (FileKind::GradleGroovy, "build.gradle"),
    (FileKind::GradleKotlin, "build.gradle.kts"),
    (FileKind::GradleProperties, "gradle.properties"),
    (FileKind::VersionCatalog, "libs.versions.toml"),
];

fn style(selector: u8) -> Style {
    Style {
        use_tabs: selector & 0b0000_1000 != 0,
        max_blank_lines: usize::from((selector >> 4) & 0b11),
        gradle: GradleStyle {
            sort_dependencies: selector & 0b0000_0100 != 0,
        },
        ..Style::default()
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    let Ok(source) = std::str::from_utf8(rest) else {
        return;
    };

    let (kind, name) = KINDS[usize::from(selector & 0b11)];
    let path = Path::new(name);
    let style = style(selector);

    let Ok(formatted) = format_file(kind, source, &style, path) else {
        return;
    };
    let again = format_file(kind, &formatted, &style, path)
        .unwrap_or_else(|error| panic!("the formatted output no longer formats: {error}"));

    assert_eq!(again, formatted, "formatting is not idempotent");
});
