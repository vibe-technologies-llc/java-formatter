use std::{io, path::PathBuf};

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnsafeReason {
    OutputDoesNotParse,
    TokensChanged { line: usize },
    CommentsChanged,
    ImportResolutionChanged { name: String },
}

impl std::fmt::Display for UnsafeReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OutputDoesNotParse => f.write_str("the formatted output no longer parses"),

            Self::TokensChanged { line } => {
                write!(f, "the formatted output changes the code near line {line}")
            }

            Self::CommentsChanged => f.write_str("the formatted output changes a comment"),

            Self::ImportResolutionChanged { name } => {
                write!(f, "the formatted imports change what `{name}` refers to")
            }
        }
    }
}

#[derive(Debug, Error)]
pub enum TomlParseError {
    #[error("{0}")]
    Rejected(toml::de::Error),
    #[error("{0}")]
    Unreadable(toml_edit::TomlError),
}

pub fn parse_toml_document(
    text: &str,
) -> std::result::Result<toml_edit::DocumentMut, TomlParseError> {
    toml::de::DeTable::parse(text).map_err(TomlParseError::Rejected)?;
    text.parse().map_err(TomlParseError::Unreadable)
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },

    #[error("reading standard input: {0}")]
    Stdin(io::Error),

    #[error("writing standard output: {0}")]
    Stdout(io::Error),

    #[error("{path}: not valid UTF-8")]
    InvalidUtf8 { path: PathBuf },

    #[error("{path}: no formatter handles this file; it is not Java, Gradle or a Maven POM")]
    UnsupportedFile { path: PathBuf },

    #[error("{origin}: {source}")]
    ConfigSyntax {
        origin: String,
        source: TomlParseError,
    },

    #[error("{origin}: unknown setting `{key}`{}", suggestion.map_or_else(String::new, |s| format!(", did you mean `{s}`?")))]
    UnknownSetting {
        origin: String,
        key: String,
        suggestion: Option<&'static str>,
    },

    #[error("{origin}: `{key}` expects {expected}, found `{found}`")]
    InvalidSettingValue {
        origin: String,
        key: String,
        expected: String,
        found: String,
    },

    #[error("{origin}: unknown preset `{name}`; the presets are tecnio, intellij, google and aosp")]
    UnknownPreset { origin: String, name: String },

    #[error("{origin}: `{pattern}` is not a valid glob: {source}")]
    InvalidGlob {
        origin: String,
        pattern: String,
        source: globset::Error,
    },

    #[error("`--set {argument}` needs the form KEY=VALUE")]
    MalformedSetArgument { argument: String },

    #[error("{path}:{line}:{column}: expected {expected}, found {found}")]
    JavaSyntax {
        path: PathBuf,
        line: usize,
        column: usize,
        expected: &'static str,
        found: String,
    },

    #[error("{path}: {reason}; the file was left unchanged")]
    UnsafeFormat { path: PathBuf, reason: UnsafeReason },

    #[error("{path}: XML error at byte {position}: {source}")]
    XmlSyntax {
        path: PathBuf,
        position: u64,
        source: quick_xml::Error,
    },

    #[error("{path}: unbalanced `{delimiter}` at line {line}")]
    UnbalancedDelimiter {
        path: PathBuf,
        delimiter: char,
        line: usize,
    },

    #[error("{path}: unterminated literal starting at line {line}")]
    UnterminatedLiteral { path: PathBuf, line: usize },

    #[error("{path}: nesting deeper than {limit} levels at line {line}")]
    NestingTooDeep {
        path: PathBuf,
        line: usize,
        limit: usize,
    },

    #[error("{path}: {source}")]
    TomlSyntax {
        path: PathBuf,
        source: TomlParseError,
    },

    #[error("running git: {0}")]
    GitUnavailable(io::Error),

    #[error("{path}: not inside a git repository; --changed and --since need one")]
    NotAGitRepository { path: PathBuf },

    #[error("unknown git revision `{rev}`")]
    GitRevisionUnknown { rev: String },

    #[error("`{rev}` shares no history with HEAD, so there is no merge base to compare against")]
    GitNoMergeBase { rev: String },

    #[error("`git {command}` failed: {stderr}")]
    GitFailed { command: String, stderr: String },

    #[error("{path}: neither an IntelliJ code style nor an Eclipse formatter profile{}", root.as_ref().map_or_else(String::new, |root| format!(" (the root element is <{root}>)")))]
    UnknownCodeStyle { path: PathBuf, root: Option<String> },

    #[error(
        "{path}: the project uses the IDE scheme `{scheme}`, which is stored in the IDE's settings rather than in the project; export it from the IDE and import that file"
    )]
    NoProjectCodeStyle { path: PathBuf, scheme: String },

    #[error("{path}: the file holds no Eclipse formatter profile")]
    NoEclipseProfile { path: PathBuf },
    #[error("`git diff` printed a hunk header it cannot read: `{header}`")]
    GitHunkUnreadable { header: String },

    #[error(
        "--lines needs --stdin or exactly one file, not {}",
        describe_paths(paths)
    )]
    LinesNeedOneFile { paths: Vec<PathBuf> },

    #[cfg(feature = "cli")]
    #[error(transparent)]
    Walk(#[from] ignore::Error),

    #[cfg(feature = "cli")]
    #[error("starting the worker pool: {0}")]
    ThreadPool(#[from] rayon::ThreadPoolBuildError),
}

fn describe_paths(paths: &[PathBuf]) -> String {
    match paths {
        [only] => format!("the directory {}", only.display()),
        _ => format!("{} paths", paths.len()),
    }
}

impl Error {
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Stdin(_) => "stdin",
            Self::Stdout(_) => "stdout",
            Self::InvalidUtf8 { .. } => "invalid-utf8",
            Self::UnsupportedFile { .. } => "unsupported-file",
            Self::ConfigSyntax { .. } => "config-syntax",
            Self::UnknownSetting { .. } => "unknown-setting",
            Self::InvalidSettingValue { .. } => "invalid-setting-value",
            Self::UnknownPreset { .. } => "unknown-preset",
            Self::InvalidGlob { .. } => "invalid-glob",
            Self::MalformedSetArgument { .. } => "malformed-set",
            Self::JavaSyntax { .. } => "java-syntax",
            Self::UnsafeFormat { .. } => "unsafe-format",
            Self::XmlSyntax { .. } => "xml-syntax",
            Self::UnbalancedDelimiter { .. } => "unbalanced-delimiter",
            Self::UnterminatedLiteral { .. } => "unterminated-literal",
            Self::NestingTooDeep { .. } => "nesting-too-deep",
            Self::TomlSyntax { .. } => "toml-syntax",
            Self::GitUnavailable(_) => "git-unavailable",
            Self::NotAGitRepository { .. } => "not-a-git-repository",
            Self::GitRevisionUnknown { .. } => "git-revision-unknown",
            Self::GitNoMergeBase { .. } => "git-no-merge-base",
            Self::GitFailed { .. } => "git-failed",
            Self::UnknownCodeStyle { .. } => "unknown-code-style",
            Self::NoProjectCodeStyle { .. } => "no-project-code-style",
            Self::NoEclipseProfile { .. } => "no-eclipse-profile",
            Self::GitHunkUnreadable { .. } => "git-hunk-unreadable",
            Self::LinesNeedOneFile { .. } => "lines-need-one-file",
            #[cfg(feature = "cli")]
            Self::Walk(_) => "walk",
            #[cfg(feature = "cli")]
            Self::ThreadPool(_) => "thread-pool",
        }
    }
}
