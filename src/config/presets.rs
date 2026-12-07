use super::schema::{Value, intellij_import_layout};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Intellij,
    Google,
    Aosp,
}

impl Preset {
    pub const ALL: [Self; 3] = [Self::Intellij, Self::Google, Self::Aosp];

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "intellij" | "default" => Some(Self::Intellij),
            "google" => Some(Self::Google),
            "aosp" | "android" => Some(Self::Aosp),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Intellij => "intellij",
            Self::Google => "google",
            Self::Aosp => "aosp",
        }
    }

    pub fn values(self) -> Vec<(&'static str, Value)> {
        let (indent, continuation, width, position, layout) = match self {
            Self::Intellij => (4, 8, 120, "end", intellij_import_layout()),
            Self::Google => (2, 4, 100, "start", layout(&["static *", "", "*"])),
            Self::Aosp => (
                4,
                8,
                100,
                "start",
                layout(&[
                    "static *",
                    "",
                    "android.*",
                    "",
                    "androidx.*",
                    "",
                    "com.android.*",
                    "",
                    "*",
                    "",
                    "java.*",
                    "",
                    "javax.*",
                ]),
            ),
        };

        vec![
            ("indent-width", Value::Int(indent)),
            ("continuation-width", Value::Int(continuation)),
            ("max-width", Value::Int(width)),
            ("java.binary-operator-position", Value::Choice(position)),
            ("java.sort-annotations", Value::Choice("none")),
            ("java.argument-wrapping", Value::Choice("chop")),
            ("java.import-layout", Value::List(layout)),
            ("java.javadoc-reflow", Value::Bool(self == Self::Google)),
        ]
    }
}

fn layout(patterns: &[&str]) -> Vec<String> {
    patterns.iter().map(|&pattern| pattern.to_owned()).collect()
}
