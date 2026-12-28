use std::{fs, path::Path};

use crate::error::Error;

const PLACEHOLDER: &str = "{version}";
const MANIFEST: (&str, &str) = ("Cargo.toml", "\nversion = \"{version}\"\n");
const PLACES: [(&str, &str); 12] = [
    MANIFEST,
    (
        "Cargo.lock",
        "name = \"java-formatter\"\nversion = \"{version}\"\n",
    ),
    (
        "fuzz/Cargo.lock",
        "name = \"java-formatter\"\nversion = \"{version}\"\n",
    ),
    (
        "xtask/Cargo.toml",
        "java-formatter = { version = \"{version}\"",
    ),
    (
        "gradle-plugin/build.gradle.kts",
        "\nversion = \"{version}\"\n",
    ),
    (
        "maven-plugin/pom.xml",
        "<artifactId>java-formatter-maven-plugin</artifactId>\n    <version>{version}</version>",
    ),
    (
        "packaging/arch/PKGBUILD",
        "\npkgver={version}.r0.g0000000\n",
    ),
    ("README.md", "    <version>{version}</version>\n"),
    (
        "docs/gradle-plugin.md",
        "id(\"java-formatter\") version \"{version}\"",
    ),
    (
        "docs/maven-plugin.md",
        "java-formatter-maven-plugin:{version}`",
    ),
    ("docs/maven-plugin.md", "    <version>{version}</version>\n"),
    (
        ".github/ISSUE_TEMPLATE/bug.yml",
        "placeholder: java-formatter {version}\n",
    ),
];

pub fn run(root: &Path, version: &str) -> Result<(), Error> {
    if !is_release_version(version) {
        return Err(Error::MalformedVersion(version.to_owned()));
    }

    let current = current_version(root)?;
    let mut updates = Vec::new();

    for (file, pattern) in PLACES {
        let path = root.join(file);
        let pending = updates.iter().position(|(known, _)| *known == path);

        let text = match pending {
            Some(index) => updates.remove(index).1,
            None => read(&path)?,
        };
        let old = pattern.replace(PLACEHOLDER, &current);

        if text.matches(&old).count() != 1 {
            return Err(Error::VersionNotFound {
                path,
                version: current,
            });
        }

        let text = text.replace(&old, &pattern.replace(PLACEHOLDER, version));

        updates.push((path, text));
    }

    for (path, text) in updates {
        fs::write(&path, text).map_err(|source| Error::io(path, source))?;
    }

    eprintln!("{current} -> {version}");
    Ok(())
}

fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|source| Error::io(path, source))
}

fn current_version(root: &Path) -> Result<String, Error> {
    let path = root.join(MANIFEST.0);
    let text = read(&path)?;

    text.lines()
        .find_map(|line| line.strip_prefix("version = \"")?.strip_suffix('"'))
        .map(str::to_owned)
        .ok_or(Error::VersionMissing { path })
}

fn is_release_version(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();

    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_root;

    #[test]
    fn every_place_carries_the_current_version_and_moves_with_it() {
        let scratch = tempfile::tempdir().unwrap();
        let root = workspace_root();

        for (file, _) in PLACES {
            let copy = scratch.path().join(file);

            fs::create_dir_all(copy.parent().unwrap()).unwrap();
            fs::copy(root.join(file), copy).unwrap();
        }

        run(scratch.path(), "98.76.54").unwrap();

        for (file, pattern) in PLACES {
            let text = read(&scratch.path().join(file)).unwrap();

            assert!(
                text.contains(&pattern.replace(PLACEHOLDER, "98.76.54")),
                "{file}"
            );
        }
    }

    #[test]
    fn only_three_part_versions_are_accepted() {
        assert!(is_release_version("0.2.0"));
        assert!(is_release_version("1.10.3"));

        for version in ["", "1", "0.2", "v0.2.0", "0.2.0-rc.1", "0.02.0", "0.2.0.1"] {
            assert!(!is_release_version(version), "{version}");
        }
    }
}
