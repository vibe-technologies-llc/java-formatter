use std::{collections::BTreeMap, fmt, ops::RangeInclusive};

use toml_edit::{Item, Value as TomlValue};

use crate::error::parse_toml_document;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Choice(&'static str),
    List(Vec<String>),
    Table(BTreeMap<String, Vec<String>>),
}

fn write_strings(f: &mut fmt::Formatter<'_>, items: &[String]) -> fmt::Result {
    f.write_str("[")?;

    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            f.write_str(", ")?;
        }

        write!(f, "\"{item}\"")?;
    }
    f.write_str("]")
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(value) => write!(f, "{value}"),
            Self::Int(value) => write!(f, "{value}"),
            Self::Choice(value) => write!(f, "\"{value}\""),
            Self::List(items) => write_strings(f, items),

            Self::Table(entries) => {
                f.write_str("{")?;

                for (index, (key, items)) in entries.iter().enumerate() {
                    f.write_str(if index > 0 { ", " } else { " " })?;
                    write!(f, "\"{key}\" = ")?;
                    write_strings(f, items)?;
                }
                f.write_str(if entries.is_empty() { "}" } else { " }" })
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    Bool,
    Int(RangeInclusive<i64>),
    Choice(&'static [&'static str]),
    List,
    ElementTable,
}

impl Kind {
    pub fn expected(&self) -> String {
        match self {
            Self::Bool => "true or false".to_owned(),
            Self::Int(range) => format!("an integer in {}..={}", range.start(), range.end()),
            Self::Choice(choices) => format!("one of {}", choices.join(", ")),
            Self::List => "a list of strings".to_owned(),

            Self::ElementTable => {
                "a table of qualified annotation names to lists of distinct element names"
                    .to_owned()
            }
        }
    }

    pub fn parse_str(&self, raw: &str) -> Option<Value> {
        let trimmed = raw.trim();
        match self {
            Self::Bool => match trimmed.to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" | "on" => Some(Value::Bool(true)),
                "false" | "0" | "no" | "off" => Some(Value::Bool(false)),
                _ => None,
            },
            Self::Int(_) => trimmed.parse().ok().and_then(|value| self.int(value)),
            Self::Choice(_) => self.choice(trimmed),
            Self::List => Some(Value::List(if trimmed.is_empty() {
                Vec::new()
            } else {
                trimmed
                    .split(',')
                    .map(|item| item.trim().to_owned())
                    .collect()
            })),
            Self::ElementTable => parse_toml_document(&format!("table = {trimmed}"))
                .ok()
                .and_then(|document| element_table(document.get("table")?)),
        }
    }

    pub fn int(&self, value: i64) -> Option<Value> {
        match self {
            Self::Int(range) if range.contains(&value) => Some(Value::Int(value)),
            _ => None,
        }
    }

    pub fn choice(&self, raw: &str) -> Option<Value> {
        match self {
            Self::Choice(choices) => choices
                .iter()
                .find(|choice| choice.eq_ignore_ascii_case(raw))
                .map(|choice| Value::Choice(choice)),
            _ => None,
        }
    }
}

pub fn element_table(item: &Item) -> Option<Value> {
    let table = item.as_table_like()?;
    let mut entries = BTreeMap::new();

    for (key, value) in table.iter() {
        let elements: Vec<String> = value
            .as_array()?
            .iter()
            .map(|element| match element {
                TomlValue::String(text) => Some(text.value().clone()),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let distinct: std::collections::BTreeSet<&String> = elements.iter().collect();

        if !key.split('.').all(is_identifier)
            || !elements.iter().all(|element| is_identifier(element))
            || distinct.len() != elements.len()
        {
            return None;
        }

        entries.insert(key.to_owned(), elements);
    }
    Some(Value::Table(entries))
}

pub(crate) fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();

    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_' || first == '$')
        && chars.all(|rest| rest.is_alphanumeric() || rest == '_' || rest == '$')
}

pub struct Setting {
    pub key: &'static str,
    pub kind: Kind,
    pub default: fn() -> Value,
}

pub const LINE_ENDINGS: &[&str] = &["auto", "lf", "crlf"];
pub const OPERATOR_POSITIONS: &[&str] = &["end", "start"];
pub const ANNOTATION_ORDERS: &[&str] = &["none", "length", "alphabetical"];
pub const TRAILING_COMMAS: &[&str] = &["preserve", "add", "remove"];
pub const ARGUMENT_WRAPPINGS: &[&str] = &["chop", "fill"];
pub const WILDCARD_IMPORTS: &[&str] = &["preserve", "expand", "collapse"];
pub const EMPTY_BODIES: &[&str] = &["split", "join"];
pub const UNBRACED_BODIES: &[&str] = &["same-line", "next-line"];
pub const LOCAL_ANNOTATIONS: &[&str] = &["preserve", "inline", "by-arguments"];
pub const SECTIONS: [&str; 3] = ["java", "gradle", "maven"];

pub fn intellij_import_layout() -> Vec<String> {
    ["*", "", "javax.*", "java.*", "", "static *"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

pub static SETTINGS: &[Setting] = &[
    Setting {
        key: "indent-width",
        kind: Kind::Int(1..=16),
        default: || Value::Int(4),
    },
    Setting {
        key: "continuation-width",
        kind: Kind::Int(0..=32),
        default: || Value::Int(4),
    },
    Setting {
        key: "use-tabs",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "max-width",
        kind: Kind::Int(20..=1000),
        default: || Value::Int(120),
    },
    Setting {
        key: "line-ending",
        kind: Kind::Choice(LINE_ENDINGS),
        default: || Value::Choice("auto"),
    },
    Setting {
        key: "max-blank-lines",
        kind: Kind::Int(0..=10),
        default: || Value::Int(1),
    },
    Setting {
        key: "java.blank-lines-between-members",
        kind: Kind::Int(0..=10),
        default: || Value::Int(1),
    },
    Setting {
        key: "java.blank-lines-after-class-header",
        kind: Kind::Int(0..=10),
        default: || Value::Int(1),
    },
    Setting {
        key: "java.blank-lines-after-anonymous-class-header",
        kind: Kind::Int(0..=10),
        default: || Value::Int(0),
    },
    Setting {
        key: "java.blank-lines-before-class-end",
        kind: Kind::Int(0..=10),
        default: || Value::Int(0),
    },
    Setting {
        key: "java.keep-class-header-gap",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.binary-operator-position",
        kind: Kind::Choice(OPERATOR_POSITIONS),
        default: || Value::Choice("start"),
    },
    Setting {
        key: "java.keep-bodyless-method-gaps",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.empty-body",
        kind: Kind::Choice(EMPTY_BODIES),
        default: || Value::Choice("split"),
    },
    Setting {
        key: "java.unbraced-body",
        kind: Kind::Choice(UNBRACED_BODIES),
        default: || Value::Choice("same-line"),
    },
    Setting {
        key: "java.align-parameters",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.keep-chain-breaks",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.space-before-array-initializer",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.space-empty-for-clauses",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.local-annotations",
        kind: Kind::Choice(LOCAL_ANNOTATIONS),
        default: || Value::Choice("preserve"),
    },
    Setting {
        key: "java.paragraphs",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.javadoc-reflow",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.javadoc-align-tags",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.javadoc-split-inline-tags",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.final-locals",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.final-parameters",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.final-catch-parameters",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.sort-modifiers",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.remove-redundant-modifiers",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.sort-annotations",
        kind: Kind::Choice(ANNOTATION_ORDERS),
        default: || Value::Choice("none"),
    },
    Setting {
        key: "java.sort-annotation-elements",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.annotation-elements",
        kind: Kind::ElementTable,
        default: || Value::Table(BTreeMap::new()),
    },
    Setting {
        key: "java.dependency-annotations",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.sort-imports",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.import-layout",
        kind: Kind::List,
        default: || Value::List(intellij_import_layout()),
    },
    Setting {
        key: "java.remove-unused-imports",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.wildcard-imports",
        kind: Kind::Choice(WILDCARD_IMPORTS),
        default: || Value::Choice("preserve"),
    },
    Setting {
        key: "java.wildcard-threshold",
        kind: Kind::Int(1..=999),
        default: || Value::Int(5),
    },
    Setting {
        key: "java.add-braces",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "java.uppercase-long-suffix",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.indent-switch-cases",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "java.trailing-commas",
        kind: Kind::Choice(TRAILING_COMMAS),
        default: || Value::Choice("preserve"),
    },
    Setting {
        key: "java.argument-wrapping",
        kind: Kind::Choice(ARGUMENT_WRAPPINGS),
        default: || Value::Choice("chop"),
    },
    Setting {
        key: "gradle.sort-dependencies",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
    Setting {
        key: "maven.canonical-order",
        kind: Kind::Bool,
        default: || Value::Bool(true),
    },
    Setting {
        key: "maven.sort-dependencies",
        kind: Kind::Bool,
        default: || Value::Bool(false),
    },
];

pub const FILE_KEYS: [&str; 3] = ["root", "preset", "overrides"];

pub fn setting(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().find(|setting| setting.key == key)
}

pub fn env_var(key: &str) -> String {
    format!(
        "JAVA_FORMATTER_{}",
        key.replace(['.', '-'], "_").to_ascii_uppercase()
    )
}

pub fn suggest(key: &str) -> Option<&'static str> {
    let candidates = SETTINGS
        .iter()
        .map(|setting| setting.key)
        .chain(FILE_KEYS)
        .chain(SECTIONS)
        .chain(SETTINGS.iter().filter_map(|setting| {
            setting
                .key
                .split_once('.')
                .map(|(_, unqualified)| unqualified)
        }));

    candidates
        .map(|candidate| (distance(key, candidate), candidate))
        .filter(|(score, candidate)| *score <= candidate.len().max(key.len()) / 3 + 1)
        .min_by_key(|(score, _)| *score)
        .map(|(_, candidate)| candidate)
}

fn distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();

    for (row, a) in left.chars().enumerate() {
        let mut current = vec![row + 1; right.len() + 1];

        for (column, b) in right.iter().enumerate() {
            let substitution = previous[column] + usize::from(a != *b);

            current[column + 1] = substitution
                .min(previous[column + 1] + 1)
                .min(current[column] + 1);
        }

        previous = current;
    }
    previous[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_satisfies_its_kind() {
        for setting in SETTINGS {
            let value = (setting.default)();
            let ok = match (&setting.kind, &value) {
                (Kind::Bool, Value::Bool(_))
                | (Kind::List, Value::List(_))
                | (Kind::ElementTable, Value::Table(_)) => true,
                (Kind::Int(range), Value::Int(value)) => range.contains(value),
                (Kind::Choice(choices), Value::Choice(value)) => choices.contains(value),
                _ => false,
            };

            assert!(ok, "{}", setting.key);
        }
    }

    #[test]
    fn env_names_derive_from_keys() {
        assert_eq!(
            env_var("java.final-locals"),
            "JAVA_FORMATTER_JAVA_FINAL_LOCALS"
        );
        assert_eq!(env_var("max-width"), "JAVA_FORMATTER_MAX_WIDTH");
    }

    #[test]
    fn typos_get_a_suggestion() {
        assert_eq!(suggest("max-widht"), Some("max-width"));
        assert_eq!(suggest("final-local"), Some("final-locals"));
        assert_eq!(suggest("zzzzzzzzzzzz"), None);
    }

    #[test]
    fn strings_parse_per_kind() {
        assert_eq!(Kind::Bool.parse_str("on"), Some(Value::Bool(true)));
        assert_eq!(Kind::Int(1..=4).parse_str("5"), None);
        assert_eq!(
            Kind::Choice(LINE_ENDINGS).parse_str("CRLF"),
            Some(Value::Choice("crlf"))
        );
        assert_eq!(
            Kind::List.parse_str("a, ,b"),
            Some(Value::List(vec!["a".into(), String::new(), "b".into()]))
        );
    }
}
