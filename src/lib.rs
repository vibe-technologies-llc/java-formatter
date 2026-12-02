pub mod config;
pub mod doc;
pub mod error;
pub mod gradle;
pub mod java;
pub mod maven;
mod text;

use std::path::Path;

pub use crate::{
    config::Style,
    error::{Error, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
        let name = path.file_name()?.to_str()?;
        let lower = name.to_ascii_lowercase();

        if lower.ends_with(".java") {
            Some(Self::Java)
        } else if lower.ends_with(".gradle.kts") {
            Some(Self::GradleKotlin)
        } else if lower.ends_with(".gradle") {
            Some(Self::GradleGroovy)
        } else if lower == "gradle.properties" {
            Some(Self::GradleProperties)
        } else if lower.ends_with(".versions.toml") {
            Some(Self::VersionCatalog)
        } else if lower == "pom.xml" || lower.ends_with(".pom") {
            Some(Self::MavenPom)
        } else {
            None
        }
    }
}

pub fn format_file(kind: FileKind, source: &str, style: &Style, path: &Path) -> Result<String> {
    let decoded = text::Decoded::new(source);

    let formatted = match kind {
        FileKind::Java => java::format(&decoded.body, style, path)?,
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
