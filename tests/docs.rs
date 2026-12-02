use std::fs;

use java_formatter::config::{Preset, schema::SETTINGS};

fn read(relative: &str) -> String {
    fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative))
        .expect("the docs exist")
}

#[test]
fn every_setting_is_documented() {
    let page = read("docs/style-options.md");
    let missing: Vec<&str> = SETTINGS
        .iter()
        .map(|setting| setting.key)
        .filter(|key| !page.contains(&format!("| `{key}` |")))
        .collect();

    assert!(
        missing.is_empty(),
        "docs/style-options.md does not document {missing:?}"
    );
}

#[test]
fn every_preset_is_documented() {
    let page = read("docs/style-options.md");
    for preset in [Preset::Intellij, Preset::Google, Preset::Aosp] {
        assert!(
            page.contains(&format!("| `{}`", preset.name())),
            "{} is undocumented",
            preset.name()
        );
    }
}
