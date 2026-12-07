use super::{Entry, Imported, Mapping, Note, Origin, Reader, Reason, elements};
use crate::{
    config::schema::Value,
    error::{Error, Result},
    maven::xml::Element,
};

const PREFIX: &str = "org.eclipse.jdt.core.formatter.";
const FORMATTER_PROFILE: &str = "CodeFormatterProfile";
const FALLBACK_OPERATORS: [&str; 5] = [
    "multiplicative_operator",
    "additive_operator",
    "string_concatenation",
    "bitwise_operator",
    "logical_operator",
];
const OPERATORS: [&str; 2] = ["shift_operator", "relational_operator"];

fn id(name: &str) -> String {
    format!("{PREFIX}{name}")
}

pub(super) fn import(reader: &Reader<'_>, profiles: &Element) -> Result<Imported> {
    let mut formatters = Vec::new();

    for profile in elements(profiles).filter(|element| element.name == "profile") {
        match reader.attribute(profile, "kind")?.as_deref() {
            None | Some(FORMATTER_PROFILE) => formatters.push(profile),
            Some(_) => {}
        }
    }

    let Some(&profile) = formatters.first() else {
        return Err(Error::NoEclipseProfile {
            path: reader.path.to_path_buf(),
        });
    };
    let name = reader.attribute(profile, "name")?.unwrap_or_default();
    let notes = if formatters.len() > 1 {
        vec![Note::FirstProfile {
            name: name.clone(),
            count: formatters.len(),
        }]
    } else {
        Vec::new()
    };
    let mut mapping = Mapping::default();

    for child in elements(profile) {
        let setting = if child.name == "setting" {
            reader.attribute(child, "id")?
        } else {
            None
        };

        match setting {
            Some(setting) => mapping.push(Entry {
                name: setting,
                value: Some(reader.attribute(child, "value")?.unwrap_or_default()),
                element: child,
                legacy: false,
            }),
            None => mapping.skip_section(child, format!("<{}>", child.name), Reason::NoSetting),
        }
    }

    map_layout(&mut mapping);
    map_blank_lines(&mut mapping);
    map_operators(&mut mapping);

    let (indent_cases, _) = mapping.bool(&id("indent_switchstatements_compare_to_switch"), false);

    mapping.set("java.indent-switch-cases", Value::Bool(indent_cases));

    Ok(mapping.finish(Origin::EclipseProfile { name }, notes))
}

fn map_layout(mapping: &mut Mapping<'_>) {
    let tab_char = mapping.take(&id("tabulation.char"));
    let (tab_size, tab_size_entry) = mapping.int(&id("tabulation.size"), 4);
    let (indentation_size, indentation_entry) = mapping.int(&id("indentation.size"), 4);
    let policy = tab_char
        .as_ref()
        .map_or_else(|| "tab".to_owned(), |entry| entry.text().to_owned());

    let indent = match policy.as_str() {
        "space" | "tab" => {
            let reason = if policy == "space" {
                Reason::TabWidth
            } else {
                Reason::UnusedIndentationSize
            };

            mapping.set("use-tabs", Value::Bool(policy == "tab"));
            mapping.put_int("indent-width", tab_size, tab_size_entry);
            mapping.covered_if(indentation_entry, indentation_size, tab_size, reason);
            tab_size
        }
        other => {
            let reason = if other == "mixed" {
                Reason::MixedIndentation
            } else {
                Reason::Invalid {
                    expected: "tab, space or mixed",
                }
            };

            if let Some(entry) = tab_char {
                mapping.skip(entry, reason);
            }
            mapping.put_int("indent-width", indentation_size, indentation_entry);
            mapping.covered_if(tab_size_entry, tab_size, indentation_size, Reason::TabWidth);
            indentation_size
        }
    };

    let (continuation, entry) = mapping.int(&id("continuation_indentation"), 2);

    mapping.put_int(
        "continuation-width",
        continuation.saturating_mul(indent),
        entry,
    );

    let (array, entry) = mapping.int(&id("continuation_indentation_for_array_initializer"), 2);

    mapping.covered_if(
        entry,
        array,
        continuation,
        Reason::Shared {
            key: "continuation-width",
            source: id("continuation_indentation"),
        },
    );

    let (width, entry) = mapping.int(&id("lineSplit"), 120);

    mapping.put_int("max-width", width, entry);
}

fn map_blank_lines(mapping: &mut Mapping<'_>) {
    let (preserve, entry) = mapping.int(&id("number_of_empty_lines_to_preserve"), 1);

    mapping.put_int("max-blank-lines", preserve, entry);

    let (methods, entry) = mapping.int(&id("blank_lines_before_method"), 1);

    mapping.put_int("java.blank-lines-between-members", methods, entry);

    for name in [
        "blank_lines_before_member_type",
        "blank_lines_before_abstract_method",
    ] {
        let (value, entry) = mapping.int(&id(name), 1);

        mapping.covered_if(
            entry,
            value,
            methods,
            Reason::Shared {
                key: "java.blank-lines-between-members",
                source: id("blank_lines_before_method"),
            },
        );
    }

    let (header, entry) = mapping.int(&id("blank_lines_before_first_class_body_declaration"), 0);

    mapping.put_int("java.blank-lines-after-class-header", header, entry);

    let (end, entry) = mapping.int(&id("blank_lines_after_last_class_body_declaration"), 0);

    mapping.put_int("java.blank-lines-before-class-end", end, entry);
}

fn map_operators(mapping: &mut Mapping<'_>) {
    let (legacy, legacy_entry) = mapping.bool(&id("wrap_before_binary_operator"), true);
    let mut legacy_used = false;
    let mut positions = Vec::new();
    let mut entries = Vec::new();

    for operator in FALLBACK_OPERATORS {
        let name = id(&format!("wrap_before_{operator}"));

        legacy_used |= !mapping.contains(&name);

        let (before, entry) = mapping.bool(&name, legacy);

        positions.push(before);
        entries.extend(entry);
    }
    for operator in OPERATORS {
        let (before, entry) = mapping.bool(&id(&format!("wrap_before_{operator}")), true);

        positions.push(before);
        entries.extend(entry);
    }

    match legacy_entry {
        Some(entry) if !legacy_used => mapping.skip(entry, Reason::SupersededByOperators),
        Some(entry) => entries.push(entry),
        None => {}
    }

    if positions.windows(2).all(|pair| pair[0] == pair[1]) {
        let before = positions.first().copied().unwrap_or(true);

        mapping.set(
            "java.binary-operator-position",
            Value::Choice(if before { "start" } else { "end" }),
        );
    } else {
        for entry in entries {
            mapping.skip(entry, Reason::OperatorsDisagree);
        }
    }
}
