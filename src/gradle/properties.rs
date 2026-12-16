use crate::config::Style;

const LINE_TERMINATORS: [char; 2] = ['\n', '\r'];

const LINE_WHITESPACE: [char; 3] = [' ', '\t', '\x0c'];

const LINE_START_WHITESPACE: [char; 4] = [' ', '\t', '\x0c', '\u{feff}'];

enum Entry {
    Blank,
    Text(String),
}

pub fn format(source: &str, style: &Style) -> String {
    let mut entries = Vec::new();
    let mut continuing = false;

    for raw in source.split_terminator(LINE_TERMINATORS) {
        if continuing {
            continuing = ends_with_continuation(raw);
            entries.push(Entry::Text(raw.to_owned()));
            continue;
        }

        let content = raw.trim_start_matches(LINE_START_WHITESPACE);
        if content.trim().is_empty() {
            entries.push(Entry::Blank);
        } else if content.starts_with(['#', '!']) {
            entries.push(Entry::Text(content.trim_end().to_owned()));
        } else {
            continuing = ends_with_continuation(content);
            entries.push(Entry::Text(normalise_entry(content)));
        }
    }

    render(&entries, style.max_blank_lines)
}

fn render(entries: &[Entry], max_blank_lines: usize) -> String {
    let mut out = String::new();
    let mut pending = 0_usize;

    for entry in entries {
        match entry {
            Entry::Blank => pending += 1,

            Entry::Text(text) => {
                if !out.is_empty() {
                    out.push_str(&"\n".repeat(pending.min(max_blank_lines)));
                }

                pending = 0;
                out.push_str(text);
                out.push('\n');
            }
        }
    }
    out
}

fn trailing_backslashes(text: &str) -> usize {
    text.bytes().rev().take_while(|&byte| byte == b'\\').count()
}

fn ends_with_continuation(text: &str) -> bool {
    trailing_backslashes(text) % 2 == 1
}

fn key_length(content: &str) -> Option<usize> {
    let mut chars = content.char_indices();

    while let Some((index, character)) = chars.next() {
        match character {
            '\\' => {
                chars.next();
            }

            '=' | ':' | ' ' | '\t' | '\x0c' => return Some(index),
            _ => {}
        }
    }
    None
}

fn normalise_entry(content: &str) -> String {
    let Some(length) = key_length(content) else {
        return trim_safely(content);
    };

    let key = &content[..length];
    let after_key = content[length..].trim_start_matches(LINE_WHITESPACE);
    let (separated, after_separator) = match after_key.strip_prefix(['=', ':']) {
        Some(rest) => (true, rest),
        None => (false, after_key),
    };
    let value = after_separator.trim_start_matches(LINE_WHITESPACE);

    if !separated && value.is_empty() {
        return key.to_owned();
    }
    trim_safely(&format!("{key}={value}"))
}

fn trim_safely(text: &str) -> String {
    let trimmed = text.trim_end_matches(LINE_WHITESPACE);

    if trimmed.len() < text.len() && ends_with_continuation(trimmed) {
        text.to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> String {
        format(source, &Style::default())
    }

    #[test]
    fn normalises_separators() {
        let source = "a = 1\nb:2\nc 3\nd\t=\t4\n  e : five six\nf=\ng\n";

        let formatted = run(source);

        assert_eq!(formatted, "a=1\nb=2\nc=3\nd=4\ne=five six\nf=\ng\n");
    }

    #[test]
    fn escaped_separators_stay_in_the_key() {
        let formatted = run("my\\ key\\=x = value\\=y\n");

        assert_eq!(formatted, "my\\ key\\=x=value\\=y\n");
    }

    #[test]
    fn comments_and_blank_lines() {
        let source = "\n\n# comment   \n  ! bang\n\n\n\nkey=value   \n\n";

        let formatted = run(source);

        assert_eq!(formatted, "# comment\n! bang\n\nkey=value\n");
    }

    #[test]
    fn continuations_stay_verbatim() {
        let source = "org.gradle.jvmargs = -Xmx2g \\\n    -Dfile.encoding=UTF-8  \\\n      -Dx=y\nnext = 1\n";

        let formatted = run(source);

        assert_eq!(
            formatted,
            "org.gradle.jvmargs=-Xmx2g \\\n    -Dfile.encoding=UTF-8  \\\n      -Dx=y\nnext=1\n"
        );
    }

    #[test]
    fn escaped_trailing_space_is_kept() {
        let formatted = run("a = b\\ \nc = d\\\\  \n");

        assert_eq!(formatted, "a=b\\ \nc=d\\\\\n");
    }

    #[test]
    fn bare_carriage_returns_end_lines() {
        let formatted = run("a=1\rb : 2\r\r\rc\\\r  d\r");

        assert_eq!(formatted, "a=1\nb=2\n\nc\\\n  d\n");
    }

    #[test]
    fn continuation_at_end_of_file() {
        let once = run("a=b\\\n");

        assert_eq!(once, "a=b\\\n");
        assert_eq!(run(&once), once);
    }

    #[test]
    fn stray_byte_order_marks_at_line_start_are_whitespace() {
        let formatted = run("\n\n\u{feff}# comment\n");

        assert_eq!(formatted, "# comment\n");
    }

    #[test]
    fn idempotent() {
        let source = "x : 1\n\n\n# c\ny  \\\n  z\n";

        let once = run(source);

        assert_eq!(run(&once), once);
    }
}
