use std::{
    collections::BTreeMap,
    fmt::Write as _,
    path::{Path, PathBuf},
};

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use toml_edit::{DocumentMut, Item, Table, Value as TomlValue};

use super::{
    presets::Preset,
    schema::{
        FILE_KEYS, Kind, SECTIONS, SETTINGS, Value, element_table, env_var, setting, suggest,
    },
};
use crate::error::{Error, Result, parse_toml_document};

#[derive(Clone, Debug, Default)]
pub struct Layer {
    pub origin: String,
    pub preset: Option<Preset>,
    pub values: Vec<(&'static str, Value)>,
}

impl Layer {
    pub fn new(origin: impl Into<String>) -> Self {
        Self {
            origin: origin.into(),
            preset: None,
            values: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.preset.is_none() && self.values.is_empty()
    }

    pub fn set(&mut self, key: &str, raw: &str) -> Result<()> {
        if key == "preset" {
            self.preset = Some(parse_preset(&self.origin, raw)?);
            return Ok(());
        }

        let setting = known(&self.origin, key)?;
        let value = setting
            .kind
            .parse_str(raw)
            .ok_or_else(|| invalid(&self.origin, setting.key, &setting.kind, raw))?;

        self.values.push((setting.key, value));
        Ok(())
    }
}

#[derive(Debug)]
pub struct Override {
    pub patterns: GlobSet,
    pub layer: Layer,
}

#[derive(Debug)]
pub struct ConfigFile {
    pub path: PathBuf,
    pub dir: PathBuf,
    pub root: bool,
    pub base: Layer,
    pub overrides: Vec<Override>,
}

impl ConfigFile {
    pub fn parse(path: &Path, text: &str) -> Result<Self> {
        let origin = path.display().to_string();
        let document: DocumentMut =
            parse_toml_document(text).map_err(|source| Error::ConfigSyntax {
                origin: origin.clone(),
                source,
            })?;
        let dir = path.parent().map_or_default(Path::to_path_buf);

        let mut root = false;
        let mut overrides = Vec::new();
        let mut base = Layer::new(origin.clone());

        for (key, item) in document.as_table() {
            match key {
                "root" => {
                    root = item
                        .as_bool()
                        .ok_or_else(|| invalid(&origin, "root", &Kind::Bool, &render(item)))?;
                }

                "overrides" => {
                    let tables = item
                        .as_array_of_tables()
                        .ok_or_else(|| invalid(&origin, "overrides", &Kind::List, &render(item)))?;

                    for (index, table) in tables.iter().enumerate() {
                        overrides.push(parse_override(&origin, index, table)?);
                    }
                }

                _ => read_entry(&mut base, "", key, item)?,
            }
        }

        Ok(Self {
            path: path.to_path_buf(),
            dir,
            root,
            base,
            overrides,
        })
    }

    pub fn layers_for<'a>(&'a self, file: &Path) -> impl Iterator<Item = &'a Layer> {
        let relative = file.strip_prefix(&self.dir).unwrap_or(file).to_path_buf();
        std::iter::once(&self.base).chain(
            self.overrides
                .iter()
                .filter(move |entry| entry.patterns.is_match(&relative))
                .map(|entry| &entry.layer),
        )
    }
}

fn parse_override(origin: &str, index: usize, table: &Table) -> Result<Override> {
    let label = format!("{origin} [[overrides]] #{}", index + 1);
    let mut layer = Layer::new(label.clone());
    let mut builder = GlobSetBuilder::new();
    let mut any_pattern = false;

    for (key, item) in table {
        if key == "files" {
            for pattern in strings(&label, "files", item)? {
                builder.add(glob(&label, &pattern)?);
                any_pattern = true;
            }
        } else {
            read_entry(&mut layer, "", key, item)?;
        }
    }

    if !any_pattern {
        return Err(Error::InvalidSettingValue {
            origin: label,
            key: "files".to_owned(),
            expected: "a non-empty list of globs".to_owned(),
            found: "nothing".to_owned(),
        });
    }

    let patterns = builder.build().map_err(|source| Error::InvalidGlob {
        origin: label.clone(),
        pattern: "files".to_owned(),
        source,
    })?;
    Ok(Override { patterns, layer })
}

pub fn glob(origin: &str, pattern: &str) -> Result<globset::Glob> {
    let anchored = pattern.strip_prefix('/').map_or_else(
        || {
            if pattern.contains('/') {
                pattern.to_owned()
            } else {
                format!("**/{pattern}")
            }
        },
        str::to_owned,
    );
    GlobBuilder::new(&anchored)
        .literal_separator(true)
        .build()
        .map_err(|source| Error::InvalidGlob {
            origin: origin.to_owned(),
            pattern: pattern.to_owned(),
            source,
        })
}

fn read_entry(layer: &mut Layer, section: &str, key: &str, item: &Item) -> Result<()> {
    if section.is_empty() && SECTIONS.contains(&key) {
        let table = item
            .as_table_like()
            .ok_or_else(|| Error::InvalidSettingValue {
                origin: layer.origin.clone(),
                key: key.to_owned(),
                expected: "a table".to_owned(),
                found: render(item),
            })?;

        for (inner, value) in table.iter() {
            read_entry(layer, key, inner, value)?;
        }

        return Ok(());
    }

    if section.is_empty() && key == "preset" {
        let name = item.as_str().ok_or_else(|| Error::InvalidSettingValue {
            origin: layer.origin.clone(),
            key: "preset".to_owned(),
            expected: "a preset name".to_owned(),
            found: render(item),
        })?;

        layer.preset = Some(parse_preset(&layer.origin, name)?);
        return Ok(());
    }

    if section.is_empty() && FILE_KEYS.contains(&key) {
        return Err(Error::UnknownSetting {
            origin: layer.origin.clone(),
            key: key.to_owned(),
            suggestion: None,
        });
    }

    let qualified = if section.is_empty() {
        key.to_owned()
    } else {
        format!("{section}.{key}")
    };
    let setting = known(&layer.origin, &qualified)?;
    let value = from_toml(&layer.origin, setting.key, &setting.kind, item)?;

    layer.values.push((setting.key, value));
    Ok(())
}

fn from_toml(origin: &str, key: &str, kind: &Kind, item: &Item) -> Result<Value> {
    let parsed = match kind {
        Kind::Bool => item.as_bool().map(Value::Bool),
        Kind::Int(_) => item.as_integer().and_then(|value| kind.int(value)),
        Kind::Choice(_) => item.as_str().and_then(|value| kind.choice(value)),
        Kind::List => Some(Value::List(strings(origin, key, item)?)),
        Kind::ElementTable => element_table(item),
    };
    parsed.ok_or_else(|| invalid(origin, key, kind, &render(item)))
}

fn strings(origin: &str, key: &str, item: &Item) -> Result<Vec<String>> {
    let array = item
        .as_array()
        .ok_or_else(|| invalid(origin, key, &Kind::List, &render(item)))?;
    array
        .iter()
        .map(|value| match value {
            TomlValue::String(text) => Ok(text.value().clone()),
            other => Err(invalid(origin, key, &Kind::List, &other.to_string())),
        })
        .collect()
}

fn known(origin: &str, key: &str) -> Result<&'static super::schema::Setting> {
    setting(key).ok_or_else(|| Error::UnknownSetting {
        origin: origin.to_owned(),
        key: key.to_owned(),
        suggestion: suggest(key),
    })
}

fn parse_preset(origin: &str, name: &str) -> Result<Preset> {
    Preset::parse(name).ok_or_else(|| Error::UnknownPreset {
        origin: origin.to_owned(),
        name: name.to_owned(),
    })
}

fn invalid(origin: &str, key: &str, kind: &Kind, found: &str) -> Error {
    Error::InvalidSettingValue {
        origin: origin.to_owned(),
        key: key.to_owned(),
        expected: kind.expected(),
        found: found.trim().to_owned(),
    }
}

fn render(item: &Item) -> String {
    item.to_string().trim().to_owned()
}

pub fn env_layer(lookup: impl Fn(&str) -> Option<String>) -> Result<Layer> {
    let mut layer = Layer::new("environment");

    if let Some(name) = lookup("JAVA_FORMATTER_PRESET") {
        layer.preset = Some(parse_preset("JAVA_FORMATTER_PRESET", &name)?);
    }

    for setting in SETTINGS {
        let var = env_var(setting.key);

        if let Some(raw) = lookup(&var) {
            let value = setting
                .kind
                .parse_str(&raw)
                .ok_or_else(|| invalid(&var, setting.key, &setting.kind, &raw))?;

            layer.values.push((setting.key, value));
        }
    }
    Ok(layer)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub values: BTreeMap<&'static str, Value>,
    pub origins: BTreeMap<&'static str, String>,
}

impl Resolved {
    pub fn defaults() -> Self {
        let mut resolved = Self {
            values: BTreeMap::new(),
            origins: BTreeMap::new(),
        };

        for setting in SETTINGS {
            resolved.values.insert(setting.key, (setting.default)());
            resolved.origins.insert(setting.key, "default".to_owned());
        }
        resolved
    }

    pub fn apply(&mut self, layer: &Layer) {
        if let Some(preset) = layer.preset {
            let origin = format!("preset {} ({})", preset.name(), layer.origin);

            for (key, value) in preset.values() {
                self.values.insert(key, value);
                self.origins.insert(key, origin.clone());
            }
        }

        for (key, value) in &layer.values {
            self.values.insert(key, value.clone());
            self.origins.insert(key, layer.origin.clone());
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();

        for setting in SETTINGS {
            let value = &self.values[setting.key];
            let origin = &self.origins[setting.key];
            let _ = writeln!(out, "{} = {value}  # {origin}", setting.key);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<ConfigFile> {
        ConfigFile::parse(Path::new("/p/java-formatter.toml"), text)
    }

    #[test]
    fn malformed_inline_tables_are_rejected_without_panicking() {
        let text = "={.............................]\u{2}]..................................................\n.}\n[";

        assert!(matches!(parse(text), Err(Error::ConfigSyntax { .. })));
    }

    #[test]
    fn sections_and_shared_keys_read() {
        let file = parse(
            "root = true\npreset = \"google\"\nmax-width = 90\n[java]\nfinal-locals = true\n",
        )
        .unwrap();

        assert!(file.root);
        assert_eq!(file.base.preset, Some(Preset::Google));
        assert_eq!(
            file.base.values,
            vec![
                ("max-width", Value::Int(90)),
                ("java.final-locals", Value::Bool(true))
            ]
        );
    }

    #[test]
    fn unknown_keys_name_the_closest_one() {
        let error = parse("[java]\nfinal-local = true\n").unwrap_err();

        assert!(matches!(
            error,
            Error::UnknownSetting {
                suggestion: Some("java.final-locals"),
                ..
            } | Error::UnknownSetting {
                suggestion: Some("final-locals"),
                ..
            }
        ));
    }

    #[test]
    fn values_outside_their_range_fail() {
        assert!(matches!(
            parse("indent-width = 99\n"),
            Err(Error::InvalidSettingValue { .. })
        ));
        assert!(matches!(
            parse("line-ending = \"cr\"\n"),
            Err(Error::InvalidSettingValue { .. })
        ));
    }

    #[test]
    fn overrides_match_relative_paths() {
        let file = parse(
            "[[overrides]]\nfiles = [\"src/test/**\"]\n[overrides.java]\nparagraphs = false\n",
        )
        .unwrap();

        let test = file.layers_for(Path::new("/p/src/test/A.java")).count();
        let main = file.layers_for(Path::new("/p/src/main/A.java")).count();

        assert_eq!(test, 2);
        assert_eq!(main, 1);
    }

    #[test]
    fn presets_apply_below_their_own_layer() {
        let mut resolved = Resolved::defaults();
        let mut layer = Layer::new("cli");

        layer.preset = Some(Preset::Google);
        layer.values.push(("max-width", Value::Int(80)));
        resolved.apply(&layer);

        assert_eq!(resolved.values["max-width"], Value::Int(80));
        assert_eq!(resolved.values["indent-width"], Value::Int(2));
    }

    #[test]
    fn env_layer_reads_derived_names() {
        let layer = env_layer(|name| {
            (name == "JAVA_FORMATTER_JAVA_FINAL_LOCALS").then(|| "yes".to_owned())
        })
        .unwrap();

        assert_eq!(layer.values, vec![("java.final-locals", Value::Bool(true))]);
    }
}
