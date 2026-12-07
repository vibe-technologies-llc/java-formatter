use super::schema::{Value, intellij_import_layout, setting};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Tecnio,
    Intellij,
    Google,
    Aosp,
}

const LAYOUT_KEYS: [&str; 15] = [
    "indent-width",
    "continuation-width",
    "max-width",
    "java.binary-operator-position",
    "java.blank-lines-after-class-header",
    "java.keep-bodyless-method-gaps",
    "java.empty-body",
    "java.unbraced-body",
    "java.align-parameters",
    "java.keep-chain-breaks",
    "java.space-before-array-initializer",
    "java.local-annotations",
    "java.sort-annotations",
    "java.argument-wrapping",
    "java.import-layout",
];

const FINAL_KEYS: [&str; 3] = [
    "java.final-locals",
    "java.final-parameters",
    "java.final-catch-parameters",
];

impl Preset {
    pub const ALL: [Self; 4] = [Self::Tecnio, Self::Intellij, Self::Google, Self::Aosp];

    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "tecnio" => Some(Self::Tecnio),
            "intellij" | "default" => Some(Self::Intellij),
            "google" => Some(Self::Google),
            "aosp" | "android" => Some(Self::Aosp),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Tecnio => "tecnio",
            Self::Intellij => "intellij",
            Self::Google => "google",
            Self::Aosp => "aosp",
        }
    }

    pub fn values(self) -> Vec<(&'static str, Value)> {
        let mut values = match self {
            Self::Tecnio => LAYOUT_KEYS.iter().map(|key| (*key, default(key))).collect(),
            Self::Intellij => ide_layout(4, 8, 120, "end", intellij_import_layout()),
            Self::Google => ide_layout(2, 4, 100, "start", layout(&["static *", "", "*"])),
            Self::Aosp => ide_layout(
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

        values.push(("java.javadoc-reflow", Value::Bool(self == Self::Google)));
        values.push(("java.javadoc-align-tags", Value::Bool(self != Self::Google)));
        values.extend(
            FINAL_KEYS
                .iter()
                .map(|key| (*key, Value::Bool(self == Self::Tecnio))),
        );
        values
    }
}

fn ide_layout(
    indent: i64,
    continuation: i64,
    width: i64,
    position: &'static str,
    import_layout: Vec<String>,
) -> Vec<(&'static str, Value)> {
    vec![
        ("indent-width", Value::Int(indent)),
        ("continuation-width", Value::Int(continuation)),
        ("max-width", Value::Int(width)),
        ("java.binary-operator-position", Value::Choice(position)),
        ("java.blank-lines-after-class-header", Value::Int(0)),
        ("java.keep-bodyless-method-gaps", Value::Bool(false)),
        ("java.empty-body", Value::Choice("join")),
        ("java.unbraced-body", Value::Choice("next-line")),
        ("java.align-parameters", Value::Bool(false)),
        ("java.keep-chain-breaks", Value::Bool(false)),
        ("java.space-before-array-initializer", Value::Bool(true)),
        ("java.local-annotations", Value::Choice("inline")),
        ("java.sort-annotations", Value::Choice("none")),
        ("java.argument-wrapping", Value::Choice("chop")),
        ("java.import-layout", Value::List(import_layout)),
    ]
}

fn default(key: &str) -> Value {
    setting(key).map_or(Value::Bool(false), |setting| (setting.default)())
}

fn layout(patterns: &[&str]) -> Vec<String> {
    patterns.iter().map(|&pattern| pattern.to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_sets_the_same_keys() {
        let keys = |preset: Preset| {
            let mut keys: Vec<&str> = preset.values().into_iter().map(|(key, _)| key).collect();

            keys.sort_unstable();
            keys
        };

        for preset in Preset::ALL {
            assert_eq!(keys(preset), keys(Preset::Tecnio), "{}", preset.name());
        }
    }

    #[test]
    fn tecnio_is_the_defaults_with_final_insertion() {
        for (key, value) in Preset::Tecnio.values() {
            let expected = if FINAL_KEYS.contains(&key) {
                Value::Bool(true)
            } else {
                default(key)
            };

            assert_eq!(value, expected, "{key}");
        }
    }
}
