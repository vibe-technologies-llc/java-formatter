mod bump;
mod check;
mod comments;
mod corpus;
mod error;
mod fuzz;
mod gradle_plugin;
mod javac;
mod maven_plugin;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, Subcommand};

use crate::error::Error;

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "Development tasks for java-formatter")]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Debug, Subcommand)]
enum Task {
    #[command(about = "Run tests, clippy, rust-formatter --check and the comment check")]
    Check,
    #[command(about = "Write a new version everywhere the repository names it")]
    Bump {
        #[arg(value_name = "VERSION")]
        version: String,
    },
    #[command(about = "Fail on any comment in the repository's Rust sources")]
    NoComments {
        #[arg(value_name = "PATH")]
        paths: Vec<PathBuf>,
    },
    #[command(
        about = "Format every supported file under the given trees and report unsafe or unstable output"
    )]
    Corpus {
        #[arg(value_name = "DIR", required = true)]
        dirs: Vec<PathBuf>,
        #[arg(
            long,
            value_name = "NAME",
            default_value = "all",
            help = "A style profile from tests/support/profiles.rs, or all"
        )]
        profile: String,
        #[arg(
            long = "set",
            value_name = "KEY=VALUE",
            value_parser = parse_override,
            help = "Override one setting on top of every profile, e.g. --set java.wildcard-imports=expand"
        )]
        overrides: Vec<(String, String)>,
        #[arg(long, value_name = "DIR", default_value = "corpus-failures")]
        out: PathBuf,
        #[arg(
            long,
            help = "Also compile each changed Java file before and after formatting and compare the class files"
        )]
        javac: bool,
        #[arg(
            long,
            value_name = "PATH",
            requires = "javac",
            help = "The classpath javac compiles against"
        )]
        classpath: Option<OsString>,
    },
    #[command(
        about = "Run every fuzz target, seeding each corpus from the test fixtures and past regressions"
    )]
    Fuzz {
        #[arg(long, default_value_t = 60)]
        seconds: u64,
        #[arg(long, value_name = "NAME", help = "Run only this target")]
        target: Option<String>,
    },
    #[command(
        about = "Build the Gradle plugin and run its functional tests against a fresh debug binary"
    )]
    GradlePlugin,
    #[command(
        about = "Build the Maven plugin and run its integration tests against a fresh debug binary"
    )]
    MavenPlugin,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = workspace_root();

    let outcome = match cli.task {
        Task::Check => check::run(&root),
        Task::Bump { version } => bump::run(&root, &version),
        Task::NoComments { paths } => comments::run(&root, &paths),
        Task::Corpus {
            dirs,
            profile,
            overrides,
            out,
            javac,
            classpath,
        } => corpus_task(&dirs, &profile, &overrides, &out, javac, classpath),
        Task::Fuzz { seconds, target } => fuzz::run(&root, seconds, target.as_deref()),
        Task::GradlePlugin => gradle_plugin::run(&root),
        Task::MavenPlugin => maven_plugin::run(&root),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn workspace_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().map_or(manifest.clone(), PathBuf::from)
}

fn run_command(command: &mut std::process::Command) -> Result<(), Error> {
    let program = command.get_program().to_string_lossy().into_owned();

    eprintln!(
        "$ {program} {}",
        command
            .get_args()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    );

    let status = command.status().map_err(|source| Error::Spawn {
        program: program.clone(),
        source,
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::CommandFailed { program, status })
    }
}

fn corpus_task(
    dirs: &[PathBuf],
    profile: &str,
    overrides: &[(String, String)],
    out: &Path,
    javac: bool,
    classpath: Option<OsString>,
) -> Result<(), Error> {
    let javac = javac.then(|| javac::Javac::new(classpath)).transpose()?;

    corpus::run(dirs, profile, overrides, out, javac.as_ref())
}

fn parse_override(argument: &str) -> Result<(String, String), Error> {
    argument
        .split_once('=')
        .map(|(key, value)| (key.trim().to_owned(), value.to_owned()))
        .ok_or_else(|| Error::MalformedOverride(argument.to_owned()))
}
