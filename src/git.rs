use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use crate::error::{Error, Result};

const NOT_A_REPOSITORY: &str = "not a git repository";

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
}

impl ChangedFiles {
    pub fn contains(&self, path: &Path) -> bool {
        absolute(path).is_some_and(|path| self.files.contains(&path))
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

        let mut files = self.names(&[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=d",
            &base,
            "--",
        ])?;

        files.extend(self.names(&["ls-files", "--others", "--exclude-standard", "-z"])?);

        Ok(ChangedFiles { files })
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
