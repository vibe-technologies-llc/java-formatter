use std::path::Path;

use crate::{config::Style, error::Result};

pub fn format_pom(source: &str, _style: &Style, _path: &Path) -> Result<String> {
    Ok(source.to_owned())
}
