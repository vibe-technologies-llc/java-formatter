use std::{io, path::PathBuf, process::ExitStatus};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },

    #[error("could not start `{program}`: {source}")]
    Spawn { program: String, source: io::Error },

    #[error("`{program}` failed with {status}")]
    CommandFailed { program: String, status: ExitStatus },

    #[error("walking the tree: {0}")]
    Walk(#[from] walkdir::Error),

    #[error("unknown profile `{0}`; see tests/support/profiles.rs")]
    UnknownProfile(String),

    #[error("`{0}` is not KEY=VALUE")]
    MalformedOverride(String),

    #[error("{0}")]
    InvalidOverride(Box<java_formatter::Error>),

    #[error("profile `{profile}` is invalid: {source}")]
    InvalidProfile {
        profile: &'static str,
        source: Box<java_formatter::Error>,
    },

    #[error("building the thread pool: {0}")]
    ThreadPool(#[from] rayon::ThreadPoolBuildError),

    #[error("found {0} comments; the project allows none")]
    CommentsFound(usize),

    #[error("{0} corpus files failed; see the report above")]
    CorpusFailures(usize),

    #[error("no fuzz target is named `{0}`")]
    UnknownFuzzTarget(String),

    #[error("`{0}` is not a MAJOR.MINOR.PATCH version")]
    MalformedVersion(String),

    #[error("{path}: no package version")]
    VersionMissing { path: PathBuf },

    #[error(
        "{path}: expected exactly one mention of version {version} where the bump looks for it"
    )]
    VersionNotFound { path: PathBuf, version: String },
}

impl Error {
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
