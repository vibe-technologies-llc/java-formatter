mod catalog;
pub(crate) mod lexer;
mod properties;
mod script;
mod sort;

use std::path::Path;

use crate::{config::Style, error::Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Groovy,
    Kotlin,
}

pub fn format_script(source: &str, dialect: Dialect, style: &Style, path: &Path) -> Result<String> {
    script::format(source, dialect, style, path)
}

pub fn format_properties(source: &str, style: &Style, _path: &Path) -> Result<String> {
    Ok(properties::format(source, style))
}

pub fn format_catalog(source: &str, style: &Style, path: &Path) -> Result<String> {
    catalog::format(source, style, path)
}
