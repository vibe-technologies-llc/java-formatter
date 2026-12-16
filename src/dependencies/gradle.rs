use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use toml_edit::{DocumentMut, Item};

use super::maven::Dependency;
use crate::{
    error::parse_toml_document,
    gradle::{
        Dialect,
        lexer::{Token, TokenKind, tokenize},
    },
};

const SCRIPTS: [(&str, Dialect); 2] = [
    ("build.gradle.kts", Dialect::Kotlin),
    ("build.gradle", Dialect::Groovy),
];
const SETTINGS: [&str; 2] = ["settings.gradle.kts", "settings.gradle"];
const MAX_SCRIPT_BYTES: u64 = 8 * 1024 * 1024;
const MAP_WINDOW: usize = 16;
const OPAQUE_CALLS: [&str; 6] = [
    "project",
    "files",
    "fileTree",
    "gradleApi",
    "localGroovy",
    "kotlin",
];
const PROJECT_ACCESSORS: &str = "projects";

pub fn is_project(dir: &Path) -> bool {
    SCRIPTS.iter().any(|(name, _)| dir.join(name).is_file())
}

#[derive(Debug, Default)]
pub struct Declared {
    pub dependencies: Vec<Dependency>,
    pub opaque: bool,
}

pub fn dependencies(project: &Path) -> Declared {
    let root = build_root(project);
    let catalogs = catalogs(&root);
    let mut dirs = vec![project.to_path_buf()];

    if root != project {
        dirs.push(root);
    }

    let mut declared = Declared::default();

    for dir in dirs {
        for (name, dialect) in SCRIPTS {
            let path = dir.join(name);

            if !path.is_file() {
                continue;
            }
            if fs::metadata(&path)
                .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_SCRIPT_BYTES)
                && let Ok(source) = fs::read_to_string(&path)
            {
                script_dependencies(&source, dialect, &path, &catalogs, &mut declared);
            } else {
                declared.opaque = true;
            }
        }
    }
    declared
}

fn build_root(project: &Path) -> PathBuf {
    project
        .ancestors()
        .find(|dir| SETTINGS.iter().any(|name| dir.join(name).is_file()))
        .unwrap_or(project)
        .to_path_buf()
}

#[derive(Debug, Default)]
pub struct Catalog {
    libraries: BTreeMap<String, Dependency>,
    bundles: BTreeMap<String, Vec<String>>,
}

fn catalogs(root: &Path) -> BTreeMap<String, Catalog> {
    let Ok(entries) = fs::read_dir(root.join("gradle")) else {
        return BTreeMap::new();
    };

    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let accessor = name.strip_suffix(".versions.toml")?.to_owned();
            let text = fs::read_to_string(entry.path()).ok()?;

            Some((accessor, catalog(&text)?))
        })
        .collect()
}

fn normalize(alias: &str) -> String {
    alias.replace(['-', '_'], ".").to_ascii_lowercase()
}

pub fn catalog(text: &str) -> Option<Catalog> {
    let document: DocumentMut = parse_toml_document(text).ok()?;
    let versions: BTreeMap<String, String> = document
        .get("versions")
        .and_then(Item::as_table_like)
        .map_or_default(|table| {
            table
                .iter()
                .filter_map(|(name, item)| Some((name.to_owned(), version_of(item)?)))
                .collect()
        });
    let mut catalog = Catalog::default();

    if let Some(libraries) = document.get("libraries").and_then(Item::as_table_like) {
        for (alias, item) in libraries.iter() {
            if let Some(dependency) = library(item, &versions) {
                catalog.libraries.insert(normalize(alias), dependency);
            }
        }
    }

    if let Some(bundles) = document.get("bundles").and_then(Item::as_table_like) {
        for (name, item) in bundles.iter() {
            let members = item.as_array().map_or_default(|array| {
                array
                    .iter()
                    .filter_map(|value| value.as_str().map(normalize))
                    .collect()
            });

            catalog.bundles.insert(normalize(name), members);
        }
    }
    Some(catalog)
}

fn version_of(item: &Item) -> Option<String> {
    if let Some(text) = item.as_str() {
        return Some(text.to_owned());
    }

    let table = item.as_table_like()?;

    ["strictly", "require", "prefer"]
        .iter()
        .find_map(|key| table.get(key)?.as_str().map(str::to_owned))
}

fn library(item: &Item, versions: &BTreeMap<String, String>) -> Option<Dependency> {
    if let Some(text) = item.as_str() {
        return coordinate(text);
    }

    let table = item.as_table_like()?;
    let (group, artifact) = match table.get("module").and_then(Item::as_str) {
        Some(module) => {
            let (group, artifact) = module.split_once(':')?;
            (group.to_owned(), artifact.to_owned())
        }

        None => (
            table.get("group")?.as_str()?.to_owned(),
            table.get("name")?.as_str()?.to_owned(),
        ),
    };
    let version = table.get("version").and_then(|version| {
        let reference = version
            .as_table_like()
            .and_then(|inner| inner.get("ref"))
            .or_else(|| table.get("version.ref"))
            .and_then(Item::as_str);

        match reference {
            Some(name) => versions.get(name).cloned(),
            None => version_of(version),
        }
    });

    Some(Dependency::new(&group, &artifact, version.as_deref()))
}

pub fn coordinate(text: &str) -> Option<Dependency> {
    let text = text.split('@').next()?;
    let parts: Vec<&str> = text.split(':').collect();
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };

    if !(2..=4).contains(&parts.len()) || !valid(parts[0]) || !valid(parts[1]) {
        return None;
    }

    let mut dependency = Dependency::new(parts[0], parts[1], parts.get(2).copied());

    dependency.classifier = parts.get(3).map(|classifier| (*classifier).to_owned());
    Some(dependency)
}

fn unquote(text: &str) -> Option<&str> {
    ["\"\"\"", "\"", "'''", "'"]
        .iter()
        .find_map(|quote| text.strip_prefix(quote)?.strip_suffix(quote))
}

fn script_dependencies(
    source: &str,
    dialect: Dialect,
    path: &Path,
    catalogs: &BTreeMap<String, Catalog>,
    declared: &mut Declared,
) {
    let Ok(tokens) = tokenize(source, dialect, path) else {
        declared.opaque = true;
        return;
    };
    let tokens: Vec<Token> = tokens
        .into_iter()
        .filter(|token| !token.is_comment())
        .collect();
    let text = |index: usize| tokens.get(index).map_or("", |token| token.text(source));
    let string = |index: usize| {
        tokens
            .get(index)
            .filter(|token| token.kind == TokenKind::Literal)
            .and_then(|token| unquote(token.text(source)))
    };
    let found = &mut declared.dependencies;

    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::Literal => {
                if let Some(dependency) = string(index).and_then(coordinate) {
                    found.push(dependency);
                }
            }

            TokenKind::Identifier
                if OPAQUE_CALLS.contains(&text(index)) && text(index + 1) == "("
                    || text(index) == PROJECT_ACCESSORS && text(index + 1) == "." =>
            {
                declared.opaque = true;
            }

            TokenKind::Identifier
                if text(index) == "group" && matches!(text(index + 1), ":" | "=") =>
            {
                let value = |key: &str| {
                    (index..tokens.len().min(index + MAP_WINDOW))
                        .find(|at| text(*at) == key && matches!(text(at + 1), ":" | "="))
                        .and_then(|at| string(at + 2))
                };

                if let (Some(group), Some(name)) = (value("group"), value("name")) {
                    found.push(Dependency::new(group, name, value("version")));
                }
            }

            TokenKind::Identifier
                if catalogs.contains_key(text(index))
                    && text(index - usize::from(index > 0)) != "." =>
            {
                let mut segments = Vec::new();
                let mut at = index + 1;

                while text(at) == "."
                    && tokens
                        .get(at + 1)
                        .is_some_and(|next| next.kind == TokenKind::Identifier)
                {
                    segments.push(text(at + 1).to_ascii_lowercase());
                    at += 2;
                }

                let resolved = accessor(&catalogs[text(index)], &segments);

                declared.opaque |= resolved.is_empty()
                    && !matches!(
                        segments.first().map(String::as_str),
                        Some("versions" | "plugins")
                    );
                found.extend(resolved);
            }

            _ => {}
        }
    }
}

fn accessor(catalog: &Catalog, segments: &[String]) -> Vec<Dependency> {
    if segments.first().map(String::as_str) == Some("bundles") {
        return (2..=segments.len())
            .rev()
            .find_map(|end| catalog.bundles.get(&segments[1..end].join(".")))
            .map_or_default(|members| {
                members
                    .iter()
                    .filter_map(|member| catalog.libraries.get(member).cloned())
                    .collect()
            });
    }

    (1..=segments.len())
        .rev()
        .find_map(|end| catalog.libraries.get(&segments[..end].join(".")))
        .cloned()
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(script: &str, dialect: Dialect, catalogs: &BTreeMap<String, Catalog>) -> Declared {
        let mut declared = Declared::default();
        let path = match dialect {
            Dialect::Kotlin => Path::new("build.gradle.kts"),
            Dialect::Groovy => Path::new("build.gradle"),
        };

        script_dependencies(script, dialect, path, catalogs, &mut declared);
        declared
    }

    fn keys(declared: &Declared) -> Vec<String> {
        declared
            .dependencies
            .iter()
            .map(|dependency| {
                format!(
                    "{}:{}:{}",
                    dependency.group,
                    dependency.artifact,
                    dependency.version.as_deref().unwrap_or("?")
                )
            })
            .collect()
    }

    #[test]
    fn kotlin_strings_maps_and_catalog_accessors_are_found() {
        let catalog = catalog(
            "[versions]\njackson = \"2.17.0\"\n[libraries]\njackson-annotations = { module = \"com.fasterxml.jackson.core:jackson-annotations\", version.ref = \"jackson\" }\njunit_api = { group = \"org.junit.jupiter\", name = \"junit-jupiter-api\", version = { strictly = \"5.10.2\" } }\nguava = \"com.google.guava:guava:33.0.0-jre\"\n[bundles]\ntesting = [\"junit-api\"]\n",
        )
        .unwrap();
        let catalogs = BTreeMap::from([("libs".to_owned(), catalog)]);
        let script = "plugins { id(\"java\") }\ndependencies {\n    implementation(libs.jackson.annotations)\n    implementation(libs.guava.get())\n    testImplementation(libs.bundles.testing)\n    implementation(\"org.slf4j:slf4j-api:2.0.13\")\n    runtimeOnly(group = \"org.h2\", name = \"h2\", version = \"2.2.224\")\n    implementation(platform(\"org.springframework.boot:spring-boot-dependencies:3.2.0\"))\n    // implementation(\"commented:out:1\")\n}\n";

        assert_eq!(
            keys(&scan(script, Dialect::Kotlin, &catalogs)),
            vec![
                "com.fasterxml.jackson.core:jackson-annotations:2.17.0",
                "com.google.guava:guava:33.0.0-jre",
                "org.junit.jupiter:junit-jupiter-api:5.10.2",
                "org.slf4j:slf4j-api:2.0.13",
                "org.h2:h2:2.2.224",
                "org.springframework.boot:spring-boot-dependencies:3.2.0",
            ]
        );
    }

    #[test]
    fn groovy_maps_and_versionless_coordinates_are_found() {
        let script = "dependencies {\n    compileOnly group: 'org.projectlombok', name: 'lombok', version: '1.18.30'\n    implementation 'org.springframework.boot:spring-boot-starter-web'\n    implementation \"org.x:y:${xVersion}\"\n}\n";

        assert_eq!(
            keys(&scan(script, Dialect::Groovy, &BTreeMap::new())),
            vec![
                "org.projectlombok:lombok:1.18.30",
                "org.springframework.boot:spring-boot-starter-web:?",
                "org.x:y:${xVersion}",
            ]
        );
    }

    #[test]
    fn project_file_and_plugin_dependencies_make_the_list_opaque() {
        let plain = scan(
            "plugins { java }\ndependencies { implementation(\"a:b:1\") }\n",
            Dialect::Kotlin,
            &BTreeMap::new(),
        );

        assert!(!plain.opaque);

        for script in [
            "dependencies { implementation(project(\":core\")) }",
            "dependencies { implementation(projects.core) }",
            "dependencies { implementation(files(\"lib/a.jar\")) }",
            "dependencies { implementation(kotlin(\"stdlib\")) }",
        ] {
            assert!(
                scan(script, Dialect::Kotlin, &BTreeMap::new()).opaque,
                "{script}"
            );
        }
    }
}
