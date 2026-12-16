use std::path::{Path, PathBuf};

use globset::GlobMatcher;

use super::{layers::glob, schema::Value};

#[derive(Debug)]
pub struct EditorConfig {
    pub dir: PathBuf,
    pub root: bool,
    sections: Vec<Section>,
}

#[derive(Debug)]
struct Section {
    matcher: GlobMatcher,
    pairs: Vec<(String, String)>,
}

impl EditorConfig {
    pub fn parse(path: &Path, text: &str) -> Self {
        let dir = path.parent().map_or_default(Path::to_path_buf);
        let origin = path.display().to_string();

        let mut root = false;
        let mut sections: Vec<Section> = Vec::new();
        let mut current: Option<Section> = None;
        let mut skipping = false;

        for raw in text.lines() {
            let line = raw.trim();

            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }

            if let Some(header) = line
                .strip_prefix('[')
                .and_then(|rest| rest.strip_suffix(']'))
            {
                sections.extend(current.take());
                skipping = header.contains("..");
                current = if skipping {
                    None
                } else {
                    glob(&origin, header).ok().map(|glob| Section {
                        matcher: glob.compile_matcher(),
                        pairs: Vec::new(),
                    })
                };
                continue;
            }

            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().to_ascii_lowercase();
            match current.as_mut() {
                Some(section) => section.pairs.push((key, value)),
                None if !skipping && key == "root" => root = value == "true",
                None => {}
            }
        }

        sections.extend(current);

        Self {
            dir,
            root,
            sections,
        }
    }

    pub fn values_for(&self, file: &Path, into: &mut Vec<(&'static str, Value)>) {
        let relative = file.strip_prefix(&self.dir).unwrap_or(file);

        for section in &self.sections {
            if !section.matcher.is_match(relative) {
                continue;
            }

            let tab_width = section
                .pairs
                .iter()
                .find(|(key, _)| key == "tab_width")
                .and_then(|(_, value)| value.parse::<i64>().ok());

            for (key, value) in &section.pairs {
                translate(key, value, tab_width, into);
            }
        }
    }
}

fn translate(
    key: &str,
    value: &str,
    tab_width: Option<i64>,
    into: &mut Vec<(&'static str, Value)>,
) {
    match key {
        "indent_style" => match value {
            "tab" => into.push(("use-tabs", Value::Bool(true))),
            "space" => into.push(("use-tabs", Value::Bool(false))),
            _ => {}
        },

        "indent_size" => {
            let size = if value == "tab" {
                tab_width
            } else {
                value.parse().ok()
            };

            if let Some(size) = size.filter(|size| (1..=16).contains(size)) {
                into.push(("indent-width", Value::Int(size)));
                into.push(("continuation-width", Value::Int(size)));
            }
        }

        "max_line_length" => {
            if let Some(width) = value
                .parse::<i64>()
                .ok()
                .filter(|width| (20..=1000).contains(width))
            {
                into.push(("max-width", Value::Int(width)));
            }
        }

        "end_of_line" => match value {
            "lf" => into.push(("line-ending", Value::Choice("lf"))),
            "crlf" => into.push(("line-ending", Value::Choice("crlf"))),
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_sections_translate() {
        let config = EditorConfig::parse(
            Path::new("/p/.editorconfig"),
            "root = true\n[*]\nindent_style = space\n[*.{java,kt}]\nindent_size = 2\nmax_line_length = 100\n[*.md]\nindent_size = 8\n",
        );
        let mut values = Vec::new();

        config.values_for(Path::new("/p/src/A.java"), &mut values);

        assert!(config.root);
        assert_eq!(
            values,
            vec![
                ("use-tabs", Value::Bool(false)),
                ("indent-width", Value::Int(2)),
                ("continuation-width", Value::Int(2)),
                ("max-width", Value::Int(100)),
            ]
        );
    }
}
