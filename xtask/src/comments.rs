use std::{
    fs,
    path::{Path, PathBuf},
};

use walkdir::WalkDir;

use crate::error::Error;

const SKIPPED_DIRS: [&str; 6] = [
    "target",
    ".git",
    "corpus",
    "artifacts",
    "coverage",
    "corpus-failures",
];

pub fn run(root: &Path, paths: &[PathBuf]) -> Result<(), Error> {
    let roots = if paths.is_empty() {
        vec![root.to_path_buf()]
    } else {
        paths.to_vec()
    };

    let mut found = 0;

    for start in roots {
        let walker = WalkDir::new(&start).into_iter().filter_entry(|entry| {
            !(entry.file_type().is_dir()
                && SKIPPED_DIRS.iter().any(|dir| entry.file_name() == *dir))
        });

        for entry in walker {
            let entry = entry?;

            if !entry.file_type().is_file()
                || entry.path().extension().is_none_or(|ext| ext != "rs")
            {
                continue;
            }

            let text = fs::read_to_string(entry.path())
                .map_err(|source| Error::io(entry.path(), source))?;

            for line in comment_lines(&text) {
                eprintln!("{}:{line}: comment", entry.path().display());
                found += 1;
            }
        }
    }

    if found == 0 {
        Ok(())
    } else {
        Err(Error::CommentsFound(found))
    }
}

pub fn comment_lines(text: &str) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut line = 1;
    let mut index = 0;

    let is_ident = |ch: char| ch.is_alphanumeric() || ch == '_';

    while index < chars.len() {
        let ch = chars[index];
        let next = chars.get(index + 1).copied();
        match ch {
            '\n' => {
                line += 1;
                index += 1;
            }

            '/' if next == Some('/') => {
                lines.push(line);

                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }

            '/' if next == Some('*') => {
                lines.push(line);

                let mut depth = 0;

                while index < chars.len() {
                    if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
                        depth += 1;
                        index += 2;
                    } else if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
                        depth -= 1;
                        index += 2;

                        if depth == 0 {
                            break;
                        }
                    } else {
                        if chars[index] == '\n' {
                            line += 1;
                        }

                        index += 1;
                    }
                }
            }

            '"' => {
                index += 1;

                while index < chars.len() && chars[index] != '"' {
                    if chars[index] == '\\' {
                        index += 1;
                    }

                    if chars.get(index) == Some(&'\n') {
                        line += 1;
                    }

                    index += 1;
                }

                index += 1;
            }

            'r' if raw_string_start(&chars, index, is_ident) => {
                index += 1;

                let mut hashes = 0;

                while chars.get(index) == Some(&'#') {
                    hashes += 1;
                    index += 1;
                }

                index += 1;

                while index < chars.len() {
                    if chars[index] == '"'
                        && (1..=hashes).all(|offset| chars.get(index + offset) == Some(&'#'))
                    {
                        index += 1 + hashes;
                        break;
                    }

                    if chars[index] == '\n' {
                        line += 1;
                    }

                    index += 1;
                }
            }

            '\'' => {
                if next == Some('\\') {
                    index += 2;

                    while index < chars.len() && chars[index] != '\'' {
                        index += 1;
                    }

                    index += 1;
                } else if chars.get(index + 2) == Some(&'\'') {
                    index += 3;
                } else {
                    index += 1;
                }
            }

            _ if is_ident(ch) => {
                while index < chars.len() && is_ident(chars[index]) {
                    if chars[index] == 'r' && raw_string_start(&chars, index, is_ident) {
                        break;
                    }

                    index += 1;
                }
            }

            _ => index += 1,
        }
    }
    lines
}

fn raw_string_start(chars: &[char], index: usize, is_ident: impl Fn(char) -> bool) -> bool {
    let prefix_ok = match index.checked_sub(1).map(|before| chars[before]) {
        None => true,
        Some('b' | 'c') => index
            .checked_sub(2)
            .is_none_or(|before| !is_ident(chars[before])),
        Some(before) => !is_ident(before),
    };

    if !prefix_ok {
        return false;
    }

    let mut cursor = index + 1;

    while chars.get(cursor) == Some(&'#') {
        cursor += 1;
    }
    chars.get(cursor) == Some(&'"') && (cursor > index + 1 || chars.get(index + 1) == Some(&'"'))
}

#[cfg(test)]
mod tests {
    use super::comment_lines;

    #[test]
    fn finds_line_and_block_comments() {
        assert_eq!(
            comment_lines("let a = 1;\n// x\nlet b = 2; /* y\n z */\n"),
            vec![2, 3]
        );
    }

    #[test]
    fn ignores_comment_markers_inside_literals() {
        let source = "let a = \"// no\";\nlet b = r#\"/* no */\"#;\nlet c = '/';\nfn f<'a>(x: &'a str) {}\nlet url = br\"//x\";\n";

        assert_eq!(comment_lines(source), [] as [usize; 0]);
    }

    #[test]
    fn nested_block_comments_count_once() {
        assert_eq!(comment_lines("/* a /* b */ c */\nlet x = 1;\n"), vec![1]);
    }
}
