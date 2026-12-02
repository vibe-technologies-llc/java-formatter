#![no_main]

use std::path::Path;

use java_formatter::{
    Style,
    config::{ConfigFile, Resolved},
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let path = Path::new("/project/java-formatter.toml");
    let Ok(config) = ConfigFile::parse(path, text) else {
        return;
    };
    let mut resolved = Resolved::defaults();
    for file in [
        "/project/A.java",
        "/project/src/test/B.java",
        "/project/build.gradle.kts",
    ] {
        for layer in config.layers_for(Path::new(file)) {
            resolved.apply(layer);
        }
    }
    let style = Style::from_values(&resolved.values);
    assert!(style.max_width > 0);
    let _ = resolved.render();
});
