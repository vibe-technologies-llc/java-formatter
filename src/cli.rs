use std::{io::Write, path::PathBuf};

use clap::{CommandFactory, Parser, ValueEnum};
pub use clap_complete::Shell;

use crate::{git::Baseline, lines::LineRange};

const BIN_NAME: &str = "java-formatter";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum MessageFormat {
    Human,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Parser)]
#[command(
    name = BIN_NAME,
    version,
    about = "Format Java sources, Gradle scripts and Maven POMs",
    after_help = "Settings come from built-in defaults, a preset, the global config file, .editorconfig, every java-formatter.toml from the project root down to the file, --config-file, JAVA_FORMATTER_* variables and finally --preset/--set, each layer overriding the one before."
)]
pub struct Cli {
    #[arg(value_name = "PATH", default_value = ".")]
    pub paths: Vec<PathBuf>,

    #[arg(
        long,
        conflicts_with = "diff",
        help = "Report files that would change and exit 1, without writing"
    )]
    pub check: bool,

    #[arg(
        long,
        help = "Print a unified diff of what would change and exit 1, without writing"
    )]
    pub diff: bool,

    #[arg(
        long,
        conflicts_with_all = ["since", "stdin"],
        help = "Format only files that differ from HEAD in the working tree or index, plus untracked files"
    )]
    pub changed: bool,

    #[arg(
        long,
        value_name = "REV",
        conflicts_with = "stdin",
        help = "Format only files changed since the merge base of REV and HEAD, including uncommitted and untracked files"
    )]
    pub since: Option<String>,

    #[arg(
        long,
        conflicts_with = "stdin",
        help = "Format only the members and statements that overlap the lines changed since HEAD, or since the merge base of --since REV; narrows the files like --changed"
    )]
    pub git_diff: bool,

    #[arg(
        long = "lines",
        value_name = "START:END",
        conflicts_with_all = ["changed", "since", "git_diff"],
        help = "Format only the members and statements that overlap these lines of the input, 1-based and inclusive; repeatable, and needs --stdin or exactly one file"
    )]
    pub lines: Vec<LineRange>,

    #[arg(
        long,
        help = "Read one file from standard input and write the result to standard output"
    )]
    pub stdin: bool,

    #[arg(
        long,
        value_name = "PATH",
        requires = "stdin",
        help = "Path standard input stands for: picks the language and the configuration"
    )]
    pub stdin_filepath: Option<PathBuf>,

    #[arg(
        long,
        help = "Format the parts of a Java file that parse and keep the rest verbatim, instead of leaving a file with a syntax error alone"
    )]
    pub allow_errors: bool,

    #[arg(
        short,
        long,
        value_name = "N",
        help = "Worker threads; defaults to the number of CPUs"
    )]
    pub jobs: Option<usize>,

    #[arg(
        long,
        value_name = "FILE",
        help = "Apply this configuration file above every discovered one"
    )]
    pub config_file: Option<PathBuf>,

    #[arg(
        long,
        help = "Ignore the global config, .editorconfig and project config files"
    )]
    pub no_config: bool,

    #[arg(
        long,
        value_name = "NAME",
        help = "Apply a preset on top of the configuration: tecnio, intellij, google or aosp"
    )]
    pub preset: Option<String>,

    #[arg(
        long = "set",
        value_name = "KEY=VALUE",
        help = "Override one setting, e.g. --set java.final-locals=true"
    )]
    pub settings: Vec<String>,

    #[arg(
        long,
        value_name = "FILE",
        help = "Print every setting that applies to FILE and where it came from"
    )]
    pub print_config: Option<PathBuf>,

    #[arg(
        long,
        value_name = "FILE",
        exclusive = true,
        help = "Print the java-formatter.toml matching an IntelliJ code style or Eclipse formatter profile; what cannot be mapped is listed on standard error"
    )]
    pub import_style: Option<PathBuf>,

    #[arg(
        long,
        help = "Descend into files that .gitignore and .java-formatter-ignore exclude"
    )]
    pub no_ignore: bool,

    #[arg(long, value_enum, default_value_t = MessageFormat::Human)]
    pub message_format: MessageFormat,

    #[arg(long, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,

    #[arg(short, long, help = "Print only errors")]
    pub quiet: bool,

    #[arg(
        long,
        value_enum,
        value_name = "SHELL",
        exclusive = true,
        help = "Print the completion script for SHELL to standard output"
    )]
    pub completions: Option<Shell>,
}

impl Cli {
    pub fn baseline(&self) -> Option<Baseline> {
        match (&self.since, self.changed || self.git_diff) {
            (Some(rev), _) => Some(Baseline::Since(rev.clone())),
            (None, true) => Some(Baseline::Head),
            (None, false) => None,
        }
    }

    pub fn write_completions(shell: Shell, out: &mut impl Write) {
        clap_complete::generate(shell, &mut Self::command(), BIN_NAME, out);
    }
}
