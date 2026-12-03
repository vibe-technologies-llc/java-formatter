use std::{path::Path, process::Command};

use crate::{error::Error, run_command};

const PLUGIN_DIRECTORY: &str = "gradle-plugin";
const WRAPPER: &str = if cfg!(windows) {
    "gradlew.bat"
} else {
    "gradlew"
};

pub fn run(root: &Path) -> Result<(), Error> {
    let directory = root.join(PLUGIN_DIRECTORY);

    run_command(
        Command::new(directory.join(WRAPPER))
            .current_dir(&directory)
            .args(["build", "--console=plain", "--warning-mode=fail"]),
    )
}
