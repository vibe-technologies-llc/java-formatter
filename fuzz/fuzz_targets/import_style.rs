#![no_main]

use std::path::Path;

use java_formatter::config::{ConfigFile, import::import_text};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let Ok(imported) = import_text(Path::new("/nonexistent/codeStyles/scheme.xml"), text) else {
        return;
    };
    let toml = imported.toml();
    let _ = imported.report();

    let config = ConfigFile::parse(Path::new("/project/java-formatter.toml"), &toml);

    assert!(config.is_ok(), "{toml}");
});
