#![no_main]

use std::path::Path;

use java_formatter::{FileKind, Style, config::MavenStyle, format_file};
use libfuzzer_sys::fuzz_target;

const WIDTHS: [usize; 4] = [40, 80, 120, 200];

fn style(selector: u8) -> Style {
    Style {
        use_tabs: selector & 0b0000_0100 != 0,
        max_width: WIDTHS[usize::from((selector >> 3) & 0b11)],
        max_blank_lines: usize::from((selector >> 5) & 0b11),
        maven: MavenStyle {
            canonical_order: selector & 0b0000_0001 != 0,
            sort_dependencies: selector & 0b0000_0010 != 0,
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

    let path = Path::new("pom.xml");
    let style = style(selector);

    let Ok(formatted) = format_file(FileKind::MavenPom, source, &style, path) else {
        return;
    };
    let again = format_file(FileKind::MavenPom, &formatted, &style, path)
        .unwrap_or_else(|error| panic!("the formatted output no longer parses: {error}"));

    assert_eq!(again, formatted, "formatting is not idempotent");
});
