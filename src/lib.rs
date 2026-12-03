pub mod cli;
pub mod config;
pub mod doc;
pub mod error;
pub mod gradle;
pub mod java;
pub mod maven;
pub mod runner;
mod text;

use std::path::Path;

pub use crate::{
    config::Style,
    error::{Error, Result},
    java::index::AnnotationIndex,
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum FileKind {
    Java,
    GradleGroovy,
    GradleKotlin,
    GradleProperties,
    VersionCatalog,
    MavenPom,
}

impl FileKind {
    pub fn detect(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();

        if name == "gradle.properties" {
            return Some(Self::GradleProperties);
        }
        if name == "pom.xml" {
            return Some(Self::MavenPom);
        }

        let parts: Vec<&str> = name.rsplit('.').collect();
        match parts.as_slice() {
            ["java", _, ..] => Some(Self::Java),
            ["kts", "gradle", _, ..] => Some(Self::GradleKotlin),
            ["gradle", _, ..] => Some(Self::GradleGroovy),
            ["toml", "versions", _, ..] => Some(Self::VersionCatalog),
            ["pom", _, ..] => Some(Self::MavenPom),
            _ => None,
        }
    }
}

pub fn format_file(kind: FileKind, source: &str, style: &Style, path: &Path) -> Result<String> {
    format_file_with(kind, source, style, path, &AnnotationIndex::default())
}

pub fn format_file_with(
    kind: FileKind,
    source: &str,
    style: &Style,
    path: &Path,
    index: &AnnotationIndex,
) -> Result<String> {
    let decoded = text::Decoded::new(source);

    let formatted = match kind {
        FileKind::Java => java::format_with(&decoded.body, style, path, index)?,
        FileKind::GradleGroovy => {
            gradle::format_script(&decoded.body, gradle::Dialect::Groovy, style, path)?
        }
        FileKind::GradleKotlin => {
            gradle::format_script(&decoded.body, gradle::Dialect::Kotlin, style, path)?
        }
        FileKind::GradleProperties => gradle::format_properties(&decoded.body, style, path)?,
        FileKind::VersionCatalog => gradle::format_catalog(&decoded.body, style, path)?,
        FileKind::MavenPom => maven::format_pom(&decoded.body, style, path)?,
    };

    Ok(decoded.encode(&formatted, style.line_ending))
}
