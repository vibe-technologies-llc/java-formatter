#[cfg(feature = "cli")]
pub mod cli;
pub mod config;
pub mod dependencies;
pub mod doc;
pub mod error;
#[cfg(feature = "cli")]
pub mod git;
pub mod gradle;
#[cfg(feature = "cli")]
pub mod indexes;
pub mod java;
pub mod lines;
pub mod maven;
#[cfg(feature = "cli")]
pub mod runner;
mod text;

use std::path::Path;

use crate::config::LineEnding;
#[cfg(feature = "cli")]
pub use crate::indexes::Indexes;
pub use crate::{
    config::Style,
    error::{Error, Result},
    java::index::AnnotationIndex,
    lines::{LineRange, LineSet},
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

static EMPTY_INDEX: AnnotationIndex = AnnotationIndex::new();

#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
    pub annotations: &'a AnnotationIndex,
    pub library: Option<&'a dependencies::Library>,
    pub packages: Option<&'a java::packages::Packages>,
    pub allow_errors: bool,
    pub lines: Option<&'a LineSet>,
}

impl Default for Context<'_> {
    fn default() -> Self {
        Self {
            annotations: &EMPTY_INDEX,
            library: None,
            packages: None,
            allow_errors: false,
            lines: None,
        }
    }
}

pub fn format_file(kind: FileKind, source: &str, style: &Style, path: &Path) -> Result<String> {
    format_file_with(kind, source, style, path, &Context::default())
}

pub fn format_file_with(
    kind: FileKind,
    source: &str,
    style: &Style,
    path: &Path,
    context: &Context<'_>,
) -> Result<String> {
    let decoded = text::Decoded::new(source);

    if let Some(lines) = context.lines
        && kind != FileKind::Java
        && !lines.overlaps(1, decoded.body.lines().count())
    {
        return Ok(source.to_owned());
    }

    let formatted = match kind {
        FileKind::Java => java::format_with(&decoded.body, style, path, context)?,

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

    let ending = if kind == FileKind::Java && context.lines.is_some() {
        LineEnding::Auto
    } else {
        style.line_ending
    };
    Ok(decoded.encode(&formatted, ending))
}
