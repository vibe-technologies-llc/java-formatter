mod format;
mod order;
pub(crate) mod xml;

use std::path::Path;

use crate::{config::Style, error::Result};

pub fn format_pom(source: &str, style: &Style, path: &Path) -> Result<String> {
    let source = normalise_source(source);
    let mut document = xml::parse(&source, path)?;

    order::apply(&mut document, style);
    Ok(format::print(&document, &source, style))
}

fn normalise_source(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut characters = source.trim_start_matches('\u{feff}').chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '\r' if characters.peek() == Some(&'\n') => {}
            '\r' => out.push('\n'),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_follow_the_xml_rules() {
        assert_eq!(normalise_source("a\r\nb\rc\r\r\nd"), "a\nb\nc\n\nd");
    }

    #[test]
    fn leading_byte_order_marks_are_dropped_before_parsing() {
        let style = Style::default();

        let formatted =
            format_pom("\u{feff}\u{feff}<a>x</a>", &style, Path::new("pom.xml")).unwrap();
        let stray = format_pom("\u{feff}'&ml", &style, Path::new("pom.xml"));

        assert_eq!(formatted, "<a>x</a>\n");
        assert!(stray.is_err());
    }

    #[test]
    fn carriage_returns_never_reach_the_output() {
        let style = Style::default();

        let once =
            format_pom("<a>\r\r\n<b>x\ry</b>\r</a>\r", &style, Path::new("pom.xml")).unwrap();

        assert_eq!(once, "<a>\n    <b>x\ny</b>\n</a>\n");
    }
}
