use std::{io, process::ExitCode, thread};

use clap::Parser;
use java_formatter::{cli::Cli, runner};

const MAIN_STACK: usize = 256 * 1024 * 1024;

fn main() -> ExitCode {
    let cli = Cli::parse();

    if let Some(shell) = cli.completions {
        Cli::write_completions(shell, &mut io::stdout().lock());
        return ExitCode::SUCCESS;
    }

    let code = thread::Builder::new()
        .stack_size(MAIN_STACK)
        .spawn(move || runner::run(&cli))
        .ok()
        .and_then(|handle| handle.join().ok())
        .unwrap_or(2);
    ExitCode::from(u8::try_from(code).unwrap_or(2))
}
