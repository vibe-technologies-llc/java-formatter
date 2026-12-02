use std::path::Path;

use crate::{config::Style, error::Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Groovy,
    Kotlin,
}

pub fn format_script(source: &str, _dialect: Dialect, _style: &Style, _path: &Path) -> Result<String> {
    Ok(source.to_owned())
}

pub fn format_properties(source: &str, _style: &Style, _path: &Path) -> Result<String> {
    Ok(source.to_owned())
}

pub fn format_catalog(source: &str, _style: &Style, _path: &Path) -> Result<String> {
    Ok(source.to_owned())
}
