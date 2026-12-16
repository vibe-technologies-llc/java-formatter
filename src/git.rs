use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use crate::{
    error::{Error, Result},
    lines::{LineRange, LineSet},
};

const NOT_A_REPOSITORY: &str = "not a git repository";
const HUNK_PREFIX: &[u8] = b"@@ -";
const FILE_PREFIX: &[u8] = b"+++ ";
const NEW_SIDE: &[u8] = b"b/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Baseline {
    Head,
    Since(String),
}

#[derive(Debug)]
pub struct Repository {
    root: PathBuf,
}

#[derive(Debug, Default)]
pub struct ChangedFiles {
    files: BTreeSet<PathBuf>,
    lines: Option<BTreeMap<PathBuf, LineSet>>,
}

impl ChangedFiles {
    pub fn contains(&self, path: &Path) -> bool {
        absolute(path).is_some_and(|path| self.files.contains(&path))
    }

    pub fn lines_of(&self, path: &Path) -> Option<&LineSet> {
        self.lines.as_ref()?.get(&absolute(path)?)
    }

    pub fn retain(&self, files: &mut Vec<PathBuf>) {
        files.retain(|path| self.contains(path));
    }
}

impl Repository {
    pub fn discover(dir: &Path) -> Result<Self> {
        let output = git(dir, &["rev-parse", "--show-toplevel"])?;

        if !output.status.success() {
            return Err(failure(dir, &["rev-parse", "--show-toplevel"], &output));
        }

        let text = String::from_utf8_lossy(&output.stdout);
        let root = PathBuf::from(text.strip_suffix('\n').unwrap_or(&text));

        Ok(Self {
            root: fs::canonicalize(&root).unwrap_or(root),
        })
    }

    pub fn changed_files(&self, baseline: &Baseline) -> Result<ChangedFiles> {
        let base = self.base_commit(baseline)?;

        let mut files = self.names(&diff_args(&base, &["--name-only", "-z", "--diff-filter=d"]))?;

        files.extend(self.untracked()?);

        Ok(ChangedFiles { files, lines: None })
    }

    pub fn changed_lines(&self, baseline: &Baseline) -> Result<ChangedFiles> {
        let base = self.base_commit(baseline)?;

        let modified = self.names(&diff_args(&base, &["--name-only", "-z", "--diff-filter=d"]))?;
        let added = self.names(&diff_args(&base, &["--name-only", "-z", "--diff-filter=A"]))?;
        let mut hunks = self.hunks(&diff_args(
            &base,
            &[
                "-U0",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--diff-filter=d",
            ],
        ))?;

        let lines = modified
            .iter()
            .filter(|path| !added.contains(*path))
            .map(|path| {
                let ranges = hunks.remove(path).unwrap_or_default();
                (path.clone(), LineSet::new(ranges))
            })
            .collect();
        let mut files = modified;

        files.extend(self.untracked()?);

        Ok(ChangedFiles {
            files,
            lines: Some(lines),
        })
    }

    fn untracked(&self) -> Result<BTreeSet<PathBuf>> {
        self.names(&["ls-files", "--others", "--exclude-standard", "-z"])
    }

    fn base_commit(&self, baseline: &Baseline) -> Result<String> {
        match baseline {
            Baseline::Head => self.resolve("HEAD"),

            Baseline::Since(rev) => {
                let commit = self.resolve(rev)?;
                let args = ["merge-base", &commit, "HEAD"];
                let output = git(&self.root, &args)?;

                if output.status.code() == Some(1) {
                    return Err(Error::GitNoMergeBase { rev: rev.clone() });
                }

                if !output.status.success() {
                    return Err(failure(&self.root, &args, &output));
                }
                Ok(text(&output).trim().to_string())
            }
        }
    }

    fn resolve(&self, rev: &str) -> Result<String> {
        let target = format!("{rev}^{{commit}}");
        let args = [
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &target,
        ];
        let output = git(&self.root, &args)?;

        match output.status.code() {
            Some(0) => Ok(text(&output).trim().to_string()),
            Some(1) => Err(Error::GitRevisionUnknown {
                rev: rev.to_string(),
            }),
            _ => Err(failure(&self.root, &args, &output)),
        }
    }

    fn names(&self, args: &[&str]) -> Result<BTreeSet<PathBuf>> {
        let output = git(&self.root, args)?;

        if !output.status.success() {
            return Err(failure(&self.root, args, &output));
        }

        Ok(output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| self.root.join(String::from_utf8_lossy(name).as_ref()))
            .collect())
    }

    fn hunks(&self, args: &[&str]) -> Result<BTreeMap<PathBuf, Vec<LineRange>>> {
        let output = git(&self.root, args)?;

        if !output.status.success() {
            return Err(failure(&self.root, args, &output));
        }

        let mut hunks: BTreeMap<PathBuf, Vec<LineRange>> = BTreeMap::new();
        let mut current: Option<PathBuf> = None;
        let mut remaining = 0usize;

        for line in output.stdout.split(|byte| *byte == b'\n') {
            if remaining > 0 {
                if !line.starts_with(b"\\") {
                    remaining -= 1;
                }

                continue;
            }
            if let Some(name) = line.strip_prefix(FILE_PREFIX) {
                let name = unquote(name.strip_suffix(b"\t").unwrap_or(name));

                current = name
                    .strip_prefix(NEW_SIDE)
                    .map(|name| self.root.join(String::from_utf8_lossy(name).as_ref()));
            } else if line.starts_with(HUNK_PREFIX) {
                let hunk = Hunk::parse(line).ok_or_else(|| Error::GitHunkUnreadable {
                    header: String::from_utf8_lossy(line).into_owned(),
                })?;

                remaining = hunk.removed + hunk.added;

                if let Some(path) = &current {
                    hunks
                        .entry(path.clone())
                        .or_default()
                        .push(LineRange::from_hunk(hunk.start, hunk.added));
                }
            } else if line.starts_with(b"diff ") {
                current = None;
            }
        }
        Ok(hunks)
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Hunk {
    removed: usize,
    start: usize,
    added: usize,
}

impl Hunk {
    fn parse(line: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(line.strip_prefix(HUNK_PREFIX)?).ok()?;
        let (old, rest) = text.split_once(' ')?;
        let (new, _) = rest.strip_prefix('+')?.split_once(' ')?;
        let (_, removed) = side(old)?;
        let (start, added) = side(new)?;

        Some(Self {
            removed,
            start,
            added,
        })
    }
}

fn side(text: &str) -> Option<(usize, usize)> {
    match text.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((text.parse().ok()?, 1)),
    }
}

fn unquote(name: &[u8]) -> Vec<u8> {
    let Some(inner) = name
        .strip_prefix(b"\"")
        .and_then(|rest| rest.strip_suffix(b"\""))
    else {
        return name.to_vec();
    };

    let mut out = Vec::with_capacity(inner.len());
    let mut bytes = inner.iter().copied().peekable();

    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }

        let Some(escaped) = bytes.next() else {
            out.push(byte);
            break;
        };
        let decoded = match escaped {
            b'a' => 0x07,
            b'b' => 0x08,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 0x0b,
            b'f' => 0x0c,
            b'r' => b'\r',

            b'0'..=b'7' => {
                let mut value = u32::from(escaped - b'0');

                for _ in 0..2 {
                    if let Some(digit) = bytes.next_if(|digit| matches!(digit, b'0'..=b'7')) {
                        value = value * 8 + u32::from(digit - b'0');
                    }
                }
                u8::try_from(value).unwrap_or(u8::MAX)
            }

            other => other,
        };

        out.push(decoded);
    }
    out
}

fn diff_args<'a>(base: &'a str, options: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "diff",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
    ];

    args.extend_from_slice(options);
    args.extend([base, "--"]);
    args
}

fn git(dir: &Path, args: &[&str]) -> Result<Output> {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .output()
        .map_err(Error::GitUnavailable)
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn failure(dir: &Path, args: &[&str], output: &Output) -> Error {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if stderr.contains(NOT_A_REPOSITORY) {
        return Error::NotAGitRepository {
            path: dir.to_path_buf(),
        };
    }
    Error::GitFailed {
        command: args.join(" "),
        stderr,
    }
}

fn absolute(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));

    Some(fs::canonicalize(parent).ok()?.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunk_headers_read_both_sides_with_and_without_counts() {
        assert_eq!(
            Hunk::parse(b"@@ -3,2 +4,5 @@ class A {"),
            Some(Hunk {
                removed: 2,
                start: 4,
                added: 5,
            })
        );
        assert_eq!(
            Hunk::parse(b"@@ -7 +7 @@"),
            Some(Hunk {
                removed: 1,
                start: 7,
                added: 1,
            })
        );
        assert_eq!(
            Hunk::parse(b"@@ -10,3 +9,0 @@"),
            Some(Hunk {
                removed: 3,
                start: 9,
                added: 0,
            })
        );

        assert_eq!(Hunk::parse(b"@@ -x +1 @@"), None);
        assert_eq!(Hunk::parse(b"@@ -1"), None);
    }

    #[test]
    fn quoted_paths_lose_their_escapes() {
        assert_eq!(unquote(b"b/plain name.java"), b"b/plain name.java");
        assert_eq!(unquote(b"\"b/tab\\there.java\""), b"b/tab\there.java");
        assert_eq!(unquote(b"\"b/\\\"q\\\\.java\""), b"b/\"q\\.java");
        assert_eq!(
            unquote(b"\"b/caf\\303\\251.java\""),
            "b/caf\u{e9}.java".as_bytes()
        );
    }
}
