mod eclipse;
mod intellij;

use std::{
    borrow::Cow,
    fmt::{self, Write as _},
    fs,
    path::Path,
};

use quick_xml::escape::unescape;

use super::schema::{SETTINGS, Value, setting};
use crate::{
    error::{Error, Result},
    maven::xml::{self, Element, Node},
    text::Decoded,
};

const PROJECT_SCHEME: &str = "Project.xml";
const ARGUMENT_WRAPPING: &str = "java.argument-wrapping";
const DEFAULT_IDE_SCHEME: &str = "Default";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    IntellijScheme { name: String },
    EclipseProfile { name: String },
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IntellijScheme { name } => write!(f, "the IntelliJ scheme {name:?}"),
            Self::EclipseProfile { name } => write!(f, "the Eclipse profile {name:?}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    ProjectScheme { config: String, scheme: String },
    FirstProfile { name: String, count: usize },
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProjectScheme { config, scheme } => write!(
                f,
                "{config} selects the project scheme; importing the {scheme} next to it"
            ),
            Self::FirstProfile { name, count } => write!(
                f,
                "the file holds {count} formatter profiles; importing the first, {name:?}"
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Text(String),
    Entries(usize),
    Section,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    NoSetting,
    NotJava {
        language: String,
    },
    OtherSection,
    Invalid {
        expected: &'static str,
    },
    OutOfRange {
        key: &'static str,
        value: i64,
        expected: String,
    },
    Shared {
        key: &'static str,
        source: String,
    },
    TabWidth,
    MixedIndentation,
    UnusedIndentationSize,
    Braces,
    EmptyBodiesDisagree,
    UnbracedBodiesDisagree,
    PreservesLayout,
    OperatorsDisagree,
    SupersededByOperators,
    NeverWraps,
    AlwaysWraps,
    WrapIndentation,
    WrapStyle,
    WrappingDisagrees,
    OverriddenByJava,
    Repeated,
    StaticImportOnDemand,
    PackagesOnDemand,
    StaticImportsMixed,
    ModuleImports,
    WithoutSubpackages {
        package: String,
    },
    NotAPackage {
        name: String,
    },
    UnknownLayoutEntry {
        element: String,
    },
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSetting => f.write_str("java-formatter has no matching setting"),
            Self::NotJava { language } => write!(f, "it applies to {language}, not Java"),
            Self::OtherSection => f.write_str("it holds the settings of another language or tool"),
            Self::Invalid { expected } => write!(f, "expected {expected}"),
            Self::OutOfRange {
                key,
                value,
                expected,
            } => write!(f, "`{key}` would be {value}, but it takes {expected}"),

            Self::Shared { key, source } => {
                write!(f, "`{key}` is a single setting, taken from {source}")
            }

            Self::TabWidth => f.write_str("java-formatter counts a tab as `indent-width` columns"),

            Self::MixedIndentation => {
                f.write_str("java-formatter indents with tabs only or with spaces only")
            }

            Self::UnusedIndentationSize => f.write_str(
                "Eclipse reads the indent from tabulation.size unless tabulation.char is mixed",
            ),
            Self::Braces => f.write_str(
                "`java.add-braces` either always braces if, else, for, while and do bodies, or never does",
            ),
            Self::EmptyBodiesDisagree => f.write_str(
                "`java.empty-body` either splits every empty body over two lines or joins every one",
            ),
            Self::UnbracedBodiesDisagree => f.write_str(
                "`java.unbraced-body` places the bodies of if, else, for and while the same way",
            ),
            Self::PreservesLayout => f.write_str(
                "java-formatter lays out an empty body the same way whatever the source had",
            ),
            Self::OperatorsDisagree => f.write_str(
                "`java.binary-operator-position` is one position for every binary operator",
            ),
            Self::NeverWraps => f.write_str(
                "`java.argument-wrapping` always wraps a list that does not fit on its line",
            ),
            Self::AlwaysWraps => f.write_str(
                "`java.argument-wrapping` wraps a list only when it does not fit on its line",
            ),
            Self::WrapIndentation => f.write_str(
                "java-formatter indents the wrapped items of a list by `continuation-width`",
            ),
            Self::WrapStyle => f.write_str(
                "`java.argument-wrapping` either fills each line or puts every item on a line of its own",
            ),
            Self::WrappingDisagrees => f.write_str(
                "`java.argument-wrapping` is one style for argument, parameter and type lists, and the file wraps them differently",
            ),

            Self::SupersededByOperators => {
                f.write_str("the per-operator settings in the profile replace it")
            }

            Self::OverriddenByJava => f.write_str("the Java section of the scheme sets it again"),
            Self::Repeated => f.write_str("the file sets it again further on"),

            Self::StaticImportOnDemand => {
                f.write_str("java-formatter never merges static imports into a wildcard")
            }

            Self::PackagesOnDemand => f.write_str(
                "java-formatter has no list of packages that always take a wildcard; `java.wildcard-threshold` applies to every package",
            ),
            Self::StaticImportsMixed => f.write_str(
                "java-formatter always groups static imports by the `static` entries of `java.import-layout`",
            ),
            Self::ModuleImports => f.write_str(
                "java-formatter always puts module imports first, in a group of their own",
            ),
            Self::WithoutSubpackages { package } => write!(
                f,
                "`java.import-layout` patterns always take subpackages, so `{package}` alone cannot be expressed"
            ),
            Self::NotAPackage { name } => write!(f, "`{name}` is not a package name"),

            Self::UnknownLayoutEntry { element } => {
                write!(f, "<{element}> is not an import layout entry")
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrapping {
    Chop,
    Fill,
}

enum ListWrap {
    Style(Wrapping),
    Unmapped(Reason),
}

impl Wrapping {
    fn value(self) -> Value {
        Value::Choice(match self {
            Self::Chop => "chop",
            Self::Fill => "fill",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub name: String,
    pub value: Shown,
    pub reason: Reason,
}

impl fmt::Display for Skipped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            name,
            value,
            reason,
        } = self;

        match value {
            Shown::Text(text) => write!(f, "{name} = {text:?}: {reason}"),
            Shown::Entries(1) => write!(f, "{name} (1 entry): {reason}"),
            Shown::Entries(count) => write!(f, "{name} ({count} entries): {reason}"),
            Shown::Section => write!(f, "{name}: {reason}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    pub origin: Origin,
    pub values: Vec<(&'static str, Value)>,
    pub skipped: Vec<Skipped>,
    pub notes: Vec<Note>,
}

impl Imported {
    pub fn toml(&self) -> String {
        let mut out = format!(
            "# Imported by java-formatter --import-style from {}\n",
            self.origin
        );
        let ordered: Vec<(&str, &Value)> = SETTINGS
            .iter()
            .filter_map(|setting| {
                self.values
                    .iter()
                    .find(|(key, _)| *key == setting.key)
                    .map(|(key, value)| (*key, value))
            })
            .collect();
        let java: Vec<(&str, &Value)> = ordered
            .iter()
            .filter_map(|(key, value)| Some((key.strip_prefix("java.")?, *value)))
            .collect();

        for (key, value) in ordered.iter().filter(|(key, _)| !key.contains('.')) {
            let _ = writeln!(out, "{key} = {value}");
        }

        if !java.is_empty() {
            out.push_str("\n[java]\n");

            for (key, value) in java {
                let _ = writeln!(out, "{key} = {value}");
            }
        }
        out
    }

    pub fn report(&self) -> String {
        let mut out = String::new();

        for note in &self.notes {
            let _ = writeln!(out, "note: {note}");
        }

        for skipped in &self.skipped {
            let _ = writeln!(out, "skipped {skipped}");
        }
        out
    }
}

pub fn import_file(path: &Path) -> Result<Imported> {
    import_text(path, &read(path)?)
}

pub fn import_text(path: &Path, text: &str) -> Result<Imported> {
    let decoded = Decoded::new(text);
    let document = xml::parse(&decoded.body, path)?;
    let reader = Reader { path };
    let root = root_element(&document, path)?;

    match root.name.as_str() {
        "code_scheme" => intellij::import(&reader, root),
        "component" => match (root.child("code_scheme"), root.child("state")) {
            (Some(scheme), _) => intellij::import(&reader, scheme),
            (None, Some(state)) => project_config(&reader, state),
            (None, None) => Err(unknown(path, root)),
        },
        "profiles" => eclipse::import(&reader, root),
        _ => Err(unknown(path, root)),
    }
}

fn project_config(reader: &Reader<'_>, state: &Element) -> Result<Imported> {
    let mut per_project = false;
    let mut preferred = None;

    for option in elements(state).filter(|element| element.name == "option") {
        let value = reader.attribute(option, "value")?;

        match reader.attribute(option, "name")?.as_deref() {
            Some("USE_PER_PROJECT_SETTINGS") => per_project = value.as_deref() == Some("true"),
            Some("PREFERRED_PROJECT_CODE_STYLE") => preferred = value,
            _ => {}
        }
    }

    if !per_project {
        return Err(Error::NoProjectCodeStyle {
            path: reader.path.to_path_buf(),
            scheme: preferred.unwrap_or_else(|| DEFAULT_IDE_SCHEME.to_owned()),
        });
    }

    let path = reader.path.with_file_name(PROJECT_SCHEME);
    let text = read(&path)?;
    let decoded = Decoded::new(&text);

    let document = xml::parse(&decoded.body, &path)?;
    let root = root_element(&document, &path)?;
    let scheme = match root.name.as_str() {
        "code_scheme" => root,
        "component" => root
            .child("code_scheme")
            .ok_or_else(|| unknown(&path, root))?,
        _ => return Err(unknown(&path, root)),
    };

    let mut imported = intellij::import(&Reader { path: &path }, scheme)?;

    imported.notes.insert(
        0,
        Note::ProjectScheme {
            config: file_name(reader.path),
            scheme: PROJECT_SCHEME.to_owned(),
        },
    );
    Ok(imported)
}

fn read(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|source| Error::io(path, source))?;
    String::from_utf8(bytes).map_err(|_| Error::InvalidUtf8 {
        path: path.to_path_buf(),
    })
}

fn root_element<'a>(document: &'a xml::Document, path: &Path) -> Result<&'a Element> {
    document
        .children
        .iter()
        .find_map(Node::as_element)
        .ok_or_else(|| Error::UnknownCodeStyle {
            path: path.to_path_buf(),
            root: None,
        })
}

fn unknown(path: &Path, root: &Element) -> Error {
    Error::UnknownCodeStyle {
        path: path.to_path_buf(),
        root: Some(root.name.clone()),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn elements(element: &Element) -> impl Iterator<Item = &Element> {
    element.children.iter().filter_map(Node::as_element)
}

struct Reader<'a> {
    path: &'a Path,
}

impl Reader<'_> {
    fn attribute(&self, element: &Element, name: &str) -> Result<Option<String>> {
        element
            .attributes
            .iter()
            .find(|attribute| attribute.name == name)
            .map(|attribute| {
                unescape(&attribute.value)
                    .map(Cow::into_owned)
                    .map_err(|source| Error::XmlSyntax {
                        path: self.path.to_path_buf(),
                        position: u64::try_from(element.span.start).unwrap_or(u64::MAX),
                        source: source.into(),
                    })
            })
            .transpose()
    }

    fn flag(&self, element: &Element, name: &str) -> Result<bool> {
        Ok(self.attribute(element, name)?.as_deref() == Some("true"))
    }
}

struct Entry<'a> {
    name: String,
    value: Option<String>,
    element: &'a Element,
    legacy: bool,
}

impl Entry<'_> {
    fn shown(&self) -> Shown {
        match &self.value {
            Some(text) => Shown::Text(text.clone()),
            None => Shown::Entries(
                elements(self.element.child("value").unwrap_or(self.element)).count(),
            ),
        }
    }

    fn text(&self) -> &str {
        self.value.as_deref().unwrap_or_default()
    }
}

#[derive(Default)]
struct Mapping<'a> {
    entries: Vec<Entry<'a>>,
    values: Vec<(&'static str, Value)>,
    skipped: Vec<(usize, Skipped)>,
}

impl<'a> Mapping<'a> {
    fn push(&mut self, entry: Entry<'a>) {
        if let Some(index) = self
            .entries
            .iter()
            .position(|earlier| earlier.name == entry.name)
        {
            let earlier = self.entries.remove(index);
            let reason = if earlier.legacy && !entry.legacy {
                Reason::OverriddenByJava
            } else {
                Reason::Repeated
            };

            self.skip(earlier, reason);
        }

        self.entries.push(entry);
    }

    fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|entry| entry.name == name)
    }

    fn take(&mut self, name: &str) -> Option<Entry<'a>> {
        let index = self.entries.iter().position(|entry| entry.name == name)?;
        Some(self.entries.remove(index))
    }

    fn skip(&mut self, entry: Entry<'a>, reason: Reason) {
        let value = entry.shown();

        self.skip_at(entry.element, entry.name, value, reason);
    }

    fn skip_at(&mut self, element: &Element, name: String, value: Shown, reason: Reason) {
        self.skipped.push((
            element.span.start,
            Skipped {
                name,
                value,
                reason,
            },
        ));
    }

    fn skip_section(&mut self, element: &Element, name: String, reason: Reason) {
        self.skip_at(element, name, Shown::Section, reason);
    }

    fn set(&mut self, key: &'static str, value: Value) {
        self.values.push((key, value));
    }

    fn int(&mut self, name: &str, default: i64) -> (i64, Option<Entry<'a>>) {
        let Some(entry) = self.take(name) else {
            return (default, None);
        };

        if let Ok(value) = entry.text().trim().parse() {
            return (value, Some(entry));
        }

        self.skip(
            entry,
            Reason::Invalid {
                expected: "an integer",
            },
        );
        (default, None)
    }

    fn bool(&mut self, name: &str, default: bool) -> (bool, Option<Entry<'a>>) {
        let Some(entry) = self.take(name) else {
            return (default, None);
        };

        match entry.text().trim() {
            "true" => (true, Some(entry)),
            "false" => (false, Some(entry)),

            _ => {
                self.skip(
                    entry,
                    Reason::Invalid {
                        expected: "true or false",
                    },
                );
                (default, None)
            }
        }
    }

    fn put_int(&mut self, key: &'static str, value: i64, entry: Option<Entry<'a>>) {
        let Some(setting) = setting(key) else {
            return;
        };

        match (setting.kind.int(value), entry) {
            (Some(parsed), _) => self.set(key, parsed),
            (None, Some(entry)) => self.skip(
                entry,
                Reason::OutOfRange {
                    key,
                    value,
                    expected: setting.kind.expected(),
                },
            ),
            (None, None) => {}
        }
    }

    fn covered_if(&mut self, entry: Option<Entry<'a>>, value: i64, expected: i64, reason: Reason) {
        if let Some(entry) = entry
            && value != expected
        {
            self.skip(entry, reason);
        }
    }

    fn put_agreed(
        &mut self,
        key: &'static str,
        options: Vec<(Value, Option<Entry<'a>>)>,
        reason: &Reason,
    ) {
        let Some((first, _)) = options.first() else {
            return;
        };

        if options.iter().all(|(value, _)| value == first) {
            let value = first.clone();

            self.set(key, value);
            return;
        }

        for entry in options.into_iter().filter_map(|(_, entry)| entry) {
            self.skip(entry, reason.clone());
        }
    }

    fn put_wrapping(&mut self, options: Vec<(ListWrap, Option<Entry<'a>>)>) {
        let mut styles = Vec::new();

        for (wrap, entry) in options {
            match (wrap, entry) {
                (ListWrap::Style(style), entry) => styles.push((style, entry)),
                (ListWrap::Unmapped(reason), Some(entry)) => self.skip(entry, reason),
                (ListWrap::Unmapped(_), None) => {}
            }
        }

        let Some(&(first, _)) = styles.first() else {
            return;
        };

        if styles.iter().all(|(style, _)| *style == first) {
            self.set(ARGUMENT_WRAPPING, first.value());
        } else {
            for (_, entry) in styles {
                if let Some(entry) = entry {
                    self.skip(entry, Reason::WrappingDisagrees);
                }
            }
        }
    }

    fn finish(mut self, origin: Origin, notes: Vec<Note>) -> Imported {
        for entry in std::mem::take(&mut self.entries) {
            self.skip(entry, Reason::NoSetting);
        }

        self.skipped.sort_by_key(|(position, _)| *position);

        Imported {
            origin,
            values: self.values,
            skipped: self
                .skipped
                .into_iter()
                .map(|(_, skipped)| skipped)
                .collect(),
            notes,
        }
    }
}
