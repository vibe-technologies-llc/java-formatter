use crate::gradle::script::Line;

pub fn sort_dependency_runs(lines: &mut [Line]) {
    let mut start = 0;

    while start < lines.len() {
        let Some(block) = block_of(&lines[start]) else {
            start += 1;
            continue;
        };

        let length = lines[start..]
            .iter()
            .take_while(|line| block_of(line) == Some(block))
            .count();

        lines[start..start + length].sort_by_cached_key(sort_key);
        start += length;
    }
}

fn block_of(line: &Line) -> Option<usize> {
    line.declaration
        .as_ref()
        .map(|declaration| declaration.block)
}

fn sort_key(line: &Line) -> (String, String, String) {
    line.declaration
        .as_ref()
        .map_or_else(Default::default, |declaration| {
            (
                declaration.configuration.clone(),
                declaration.rest.replace(['\'', '"'], ""),
                declaration.rest.clone(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gradle::script::{Declaration, LineKind};

    fn declaration(block: usize, configuration: &str, rest: &str) -> Line {
        Line {
            text: format!("{configuration}{rest}"),
            kind: LineKind::Verbatim,
            declaration: Some(Declaration {
                block,
                configuration: configuration.to_owned(),
                rest: rest.to_owned(),
            }),
        }
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn sorts_by_configuration_then_rest() {
        let mut lines = vec![
            declaration(1, "testImplementation", " 'a'"),
            declaration(1, "implementation", " 'z'"),
            declaration(1, "implementation", " 'b'"),
            declaration(1, "api", " 'q'"),
        ];

        sort_dependency_runs(&mut lines);

        assert_eq!(
            texts(&lines),
            vec![
                "api 'q'",
                "implementation 'b'",
                "implementation 'z'",
                "testImplementation 'a'"
            ]
        );
    }

    #[test]
    fn runs_stop_at_other_lines_and_other_blocks() {
        let mut lines = vec![
            declaration(1, "b", ""),
            declaration(1, "a", ""),
            Line {
                text: "// pinned".to_owned(),
                kind: LineKind::Verbatim,
                declaration: None,
            },
            declaration(1, "d", ""),
            declaration(1, "c", ""),
            declaration(2, "f", ""),
            declaration(2, "e", ""),
        ];

        sort_dependency_runs(&mut lines);

        assert_eq!(
            texts(&lines),
            vec!["a", "b", "// pinned", "c", "d", "e", "f"]
        );
    }
}
