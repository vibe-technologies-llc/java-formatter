use std::path::Path;

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::{
    config::Style,
    error::{Error, Result, parse_toml_document},
};

const SORTED_TABLES: [&str; 4] = ["versions", "libraries", "plugins", "bundles"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leading {
    Strip,
    Keep,
    Separate,
}

struct Normaliser<'a> {
    style: &'a Style,
    first_header: Option<isize>,
}

pub fn format(source: &str, style: &Style, path: &Path) -> Result<String> {
    let source = without_carriage_returns(source);
    let mut document: DocumentMut =
        parse_toml_document(&source).map_err(|source| Error::TomlSyntax {
            path: path.to_path_buf(),
            source,
        })?;

    if style.gradle.sort_dependencies {
        for name in SORTED_TABLES {
            if let Some(Item::Table(table)) = document.get_mut(name) {
                table.sort_values();
            }
        }
    }

    let root_has_values = !document.as_table().get_values().is_empty();
    let normaliser = Normaliser {
        style,
        first_header: if root_has_values {
            None
        } else {
            first_header_position(document.as_table())
        },
    };

    normaliser.table_body(document.as_table_mut());

    let trailing = document.trailing().as_str().unwrap_or_default().to_owned();
    let trailing_comments = normaliser.lines(&trailing, Leading::Keep);

    document.set_trailing(trailing_comments);

    let rendered = document.to_string();
    let body = rendered.trim_start_matches('\n').trim_end();
    if body.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!("{body}\n"))
    }
}

fn without_carriage_returns(source: &str) -> String {
    let lines: Vec<&str> = source
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    lines.join("\n")
}

fn first_header_position(table: &Table) -> Option<isize> {
    let mut best: Option<isize> = None;

    let mut consider = |position: Option<isize>| {
        if let Some(position) = position {
            best = Some(best.map_or(position, |current| current.min(position)));
        }
    };

    for (_, item) in table {
        match item {
            Item::Table(child) if !child.is_dotted() => {
                if !child.is_implicit() {
                    consider(child.position());
                }

                consider(first_header_position(child));
            }

            Item::ArrayOfTables(array) => {
                for child in array {
                    consider(child.position());
                    consider(first_header_position(child));
                }
            }

            _ => {}
        }
    }
    best
}

fn raw(decor: Option<&toml_edit::RawString>) -> String {
    decor
        .and_then(toml_edit::RawString::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn trailing_comment(suffix: &str) -> String {
    if suffix.contains('\n') {
        return suffix.to_owned();
    }

    let comment = suffix.trim();
    if comment.is_empty() {
        String::new()
    } else {
        format!(" {comment}")
    }
}

impl Normaliser<'_> {
    fn lines(&self, raw: &str, leading: Leading) -> String {
        let mut segments: Vec<&str> = raw.split('\n').collect();

        segments.pop();

        let mut out = String::new();
        let mut pending = 0_usize;
        let mut seen_comment = false;

        for segment in segments {
            let content = segment.trim();

            if content.is_empty() {
                pending += 1;
                continue;
            }

            let blanks = match (leading, seen_comment) {
                (Leading::Strip, false) => 0,
                (Leading::Separate, false) => 1,
                _ => pending.min(self.style.max_blank_lines),
            };

            out.push_str(&"\n".repeat(blanks));
            out.push_str(content);
            out.push('\n');
            pending = 0;
            seen_comment = true;
        }

        let blanks = match (leading, seen_comment) {
            (Leading::Strip, false) => 0,
            (Leading::Separate, false) => 1,
            _ => pending.min(self.style.max_blank_lines),
        };

        out.push_str(&"\n".repeat(blanks));
        out
    }

    fn table_body(&self, table: &mut Table) {
        let mut first = true;

        for (mut key, item) in table.iter_mut() {
            match item {
                Item::Value(value) => {
                    let prefix = raw(key.leaf_decor().prefix());
                    let leading = if first { Leading::Strip } else { Leading::Keep };

                    key.leaf_decor_mut()
                        .set_prefix(self.lines(&prefix, leading));
                    key.leaf_decor_mut().set_suffix(" ");
                    self.assignment_value(value);
                    first = false;
                }

                Item::Table(child) if child.is_dotted() => {
                    self.dotted(child);
                    first = false;
                }

                Item::Table(child) => self.table(child),
                Item::ArrayOfTables(array) => self.array_of_tables(array),
                Item::None => {}
            }
        }
    }

    fn dotted(&self, table: &mut Table) {
        for (mut key, item) in table.iter_mut() {
            match item {
                Item::Value(value) => {
                    let prefix = raw(key.leaf_decor().prefix());

                    key.leaf_decor_mut()
                        .set_prefix(self.lines(&prefix, Leading::Keep));
                    key.leaf_decor_mut().set_suffix(" ");
                    self.assignment_value(value);
                }

                Item::Table(child) if child.is_dotted() => self.dotted(child),
                _ => {}
            }
        }
    }

    fn table(&self, table: &mut Table) {
        if !table.is_implicit() {
            let leading = if table.position().is_some() && table.position() == self.first_header {
                Leading::Strip
            } else {
                Leading::Separate
            };
            let prefix = raw(table.decor().prefix());
            let suffix = raw(table.decor().suffix());

            table.decor_mut().set_prefix(self.lines(&prefix, leading));
            table.decor_mut().set_suffix(trailing_comment(&suffix));
        }

        self.table_body(table);
    }

    fn array_of_tables(&self, array: &mut ArrayOfTables) {
        for table in array.iter_mut() {
            self.table(table);
        }
    }

    fn assignment_value(&self, value: &mut Value) {
        let suffix = raw(value.decor().suffix());

        value.decor_mut().set_prefix(" ");
        value.decor_mut().set_suffix(trailing_comment(&suffix));
        self.value_contents(value, 1);
    }

    fn value_contents(&self, value: &mut Value, depth: usize) {
        match value {
            Value::InlineTable(table) if single_line(&table.to_string()) => {
                inline_table(table);
            }

            Value::Array(array) if single_line(&array.to_string()) => {
                array.fmt();

                for element in array.iter_mut() {
                    self.value_contents(element, depth + 1);
                }
            }

            Value::Array(array) => self.multi_line_array(array, depth),
            _ => {}
        }
    }

    fn multi_line_array(&self, array: &mut Array, depth: usize) {
        let indent = self.style.indent_unit().repeat(depth);
        let closing = self.style.indent_unit().repeat(depth - 1);
        let count = array.len();

        for (position, element) in array.iter_mut().enumerate() {
            let prefix = raw(element.decor().prefix());
            let suffix = raw(element.decor().suffix());
            let first = position == 0;
            let last = position + 1 == count;

            let leading = if first { Leading::Strip } else { Leading::Keep };
            let normalised_prefix = match self.decor_lines(&prefix, &indent, &indent, leading) {
                Some(lines) => lines,
                None if first => String::new(),
                None => " ".to_owned(),
            };

            element.decor_mut().set_prefix(normalised_prefix);

            let normalised_suffix = if last && suffix.contains('\n') {
                self.decor_lines(&suffix, &indent, &closing, Leading::Strip)
                    .unwrap_or_default()
            } else if suffix.contains(['#', '\n']) {
                suffix
            } else {
                String::new()
            };

            element.decor_mut().set_suffix(normalised_suffix);

            self.value_contents(element, depth + 1);
        }

        let trailing = array.trailing().as_str().unwrap_or_default().to_owned();
        let normalised_trailing = self
            .decor_lines(&trailing, &indent, &closing, Leading::Strip)
            .unwrap_or_default();

        array.set_trailing(normalised_trailing);
    }

    fn decor_lines(
        &self,
        raw: &str,
        comment_indent: &str,
        final_indent: &str,
        leading: Leading,
    ) -> Option<String> {
        let (same_line, rest) = raw.split_once('\n')?;

        let mut out = String::new();
        let comment = same_line.trim();

        if !comment.is_empty() {
            out.push(' ');
            out.push_str(comment);
        }

        out.push('\n');

        let lines = self.lines(rest, leading);

        for line in lines.split_inclusive('\n') {
            if line.trim().is_empty() {
                out.push_str(line);
            } else {
                out.push_str(comment_indent);
                out.push_str(line);
            }
        }

        out.push_str(final_indent);
        Some(out)
    }
}

fn single_line(rendered: &str) -> bool {
    !rendered.contains('\n')
}

fn inline_table(table: &mut InlineTable) {
    table.fmt();
    table.set_trailing_comma(false);

    if table
        .trailing()
        .as_str()
        .is_some_and(|trailing| trailing.trim().is_empty())
    {
        table.set_trailing("");
    }

    for (mut key, value) in table.iter_mut() {
        key.leaf_decor_mut().clear();
        key.dotted_decor_mut().clear();
        value.decor_mut().clear();
        match value {
            Value::InlineTable(child) if child.is_dotted() => dotted_inline(child),
            Value::InlineTable(child) => inline_table(child),

            Value::Array(array) => {
                array.fmt();

                for element in array.iter_mut() {
                    if let Value::InlineTable(child) = element {
                        inline_table(child);
                    }
                }
            }

            _ => {}
        }
    }
}

fn dotted_inline(table: &mut InlineTable) {
    for (mut key, value) in table.iter_mut() {
        key.leaf_decor_mut().clear();
        key.dotted_decor_mut().clear();
        value.decor_mut().clear();
        match value {
            Value::InlineTable(child) if child.is_dotted() => dotted_inline(child),
            Value::InlineTable(child) => inline_table(child),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> String {
        format(source, &Style::default(), Path::new("libs.versions.toml")).unwrap()
    }

    fn run_sorted(source: &str) -> String {
        let mut style = Style::default();

        style.gradle.sort_dependencies = true;
        format(source, &style, Path::new("libs.versions.toml")).unwrap()
    }

    #[test]
    fn normalises_spacing_and_blank_lines() {
        let source = "\n\n[versions]\n\n\nkotlin   =    \"2.1.0\"    # pinned\nagp=\"8.7.0\"\n[libraries]\ncore = {module=\"androidx.core:core-ktx\",version.ref=\"core\"}\n\n\n\n[plugins]\nandroid-app = { id = \"com.android.application\" , version.ref = \"agp\" }\n";

        let formatted = run(source);

        assert_eq!(
            formatted,
            "[versions]\nkotlin = \"2.1.0\" # pinned\nagp = \"8.7.0\"\n\n[libraries]\ncore = { module = \"androidx.core:core-ktx\", version.ref = \"core\" }\n\n[plugins]\nandroid-app = { id = \"com.android.application\", version.ref = \"agp\" }\n"
        );
    }

    #[test]
    fn keeps_comments_and_header_comments() {
        let source = "# Catalog\n\n[versions]\n# The language\nkotlin = \"2.1.0\"\n\n# Libraries below\n[libraries]\nx = \"a:b:1\"\n\n# trailing\n";

        let formatted = run(source);

        assert_eq!(formatted, source);
    }

    #[test]
    fn sorts_keys_with_their_comments() {
        let source = "[versions]\nzeta = \"1\"\n# alpha is pinned\nalpha = \"2\"\nmid = \"3\"\n\n[libraries]\nb = \"g:b:1\"\na = \"g:a:1\"\n\n[bundles]\nz = [\"b\"]\na = [\"a\", \"b\"]\n\n[metadata]\nz = 1\na = 2\n";

        let formatted = run_sorted(source);

        assert_eq!(
            formatted,
            "[versions]\n# alpha is pinned\nalpha = \"2\"\nmid = \"3\"\nzeta = \"1\"\n\n[libraries]\na = \"g:a:1\"\nb = \"g:b:1\"\n\n[bundles]\na = [\"a\", \"b\"]\nz = [\"b\"]\n\n[metadata]\nz = 1\na = 2\n"
        );
    }

    #[test]
    fn multi_line_arrays_keep_comments() {
        let source = "[bundles]\ntesting = [\n\"junit\",    # unit\n      # integration\n  \"testcontainers\" ,\n\n\n\"mockk\",\n    ]\n";

        let formatted = run(source);

        assert_eq!(
            formatted,
            "[bundles]\ntesting = [\n    \"junit\", # unit\n    # integration\n    \"testcontainers\",\n\n    \"mockk\",\n]\n"
        );
    }

    #[test]
    fn single_line_arrays_and_nested_tables() {
        let source = "[libraries]\nx = {module=\"a:b\",version={strictly=\"[1,2[\",prefer=\"1.5\"}}\n[bundles]\nall = [ \"x\" ,\"y\" , ]\n";

        let formatted = run(source);

        assert_eq!(
            formatted,
            "[libraries]\nx = { module = \"a:b\", version = { strictly = \"[1,2[\", prefer = \"1.5\" } }\n\n[bundles]\nall = [\"x\", \"y\"]\n"
        );
    }

    #[test]
    fn invalid_toml_is_an_error() {
        let error = format("[versions\n", &Style::default(), Path::new("x.toml")).unwrap_err();

        assert!(matches!(error, Error::TomlSyntax { .. }));
    }

    #[test]
    fn empty_stays_empty() {
        assert_eq!(run(""), "");
        assert_eq!(run("\n\n# only\n"), "# only\n");
    }

    #[test]
    fn idempotent() {
        let source = "# head\n[versions]\na=\"1\"\n[bundles]\nb = [\n  \"x\", # c\n]\n# end\n";

        let once = run_sorted(source);

        assert_eq!(run_sorted(&once), once);
    }
}
