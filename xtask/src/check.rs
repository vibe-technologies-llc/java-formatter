use std::{path::Path, process::Command};

use crate::{comments, error::Error, run_command};

pub fn run(root: &Path) -> Result<(), Error> {
    let cargo = |args: &[&str]| {
        let mut command = Command::new("cargo");

        command.current_dir(root).args(args);
        command
    };

    run_command(&mut cargo(&["nextest", "run", "--workspace"]))?;
    run_command(&mut cargo(&["test", "--workspace", "--doc"]))?;
    run_command(&mut cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]))?;
    run_command(
        Command::new("rust-formatter")
            .current_dir(root)
            .args(["--check", "."]),
    )?;
    comments::run(root, &[])
}
