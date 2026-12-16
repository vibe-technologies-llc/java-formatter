use super::{Entry, Imported, ListWrap, Mapping, Note, Origin, Reader, Reason, Wrapping, elements};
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
const FORCE: i64 = 1;
const INDENT_MODES: i64 = 2 | 4 | 8;
const SPLIT_MASK: i64 = 16 | 32 | 64;
const NO_SPLIT: i64 = 0;
const COMPACT_SPLIT: i64 = 16;
const ONE_PER_LINE_SPLIT: i64 = 48;
const WRAPPED_LISTS: [&str; 14] = [
    "alignment_for_arguments_in_method_invocation",
    "alignment_for_arguments_in_allocation_expression",
    "alignment_for_arguments_in_qualified_allocation_expression",
    "alignment_for_arguments_in_explicit_constructor_call",
    "alignment_for_arguments_in_enum_constant",
    "alignment_for_parameters_in_method_declaration",
    "alignment_for_parameters_in_constructor_declaration",
    "alignment_for_record_components",
    "alignment_for_throws_clause_in_method_declaration",
    "alignment_for_throws_clause_in_constructor_declaration",
    "alignment_for_superinterfaces_in_type_declaration",
    "alignment_for_superinterfaces_in_enum_declaration",
    "alignment_for_superinterfaces_in_record_declaration",
    "alignment_for_permitted_types_in_type_declaration",
];

const ONE_LINE_BODIES: [&str; 11] = [
    "keep_annotation_declaration_on_one_line",
    "keep_anonymous_type_declaration_on_one_line",
    "keep_code_block_on_one_line",
    "keep_enum_declaration_on_one_line",
    "keep_if_then_body_block_on_one_line",
    "keep_lambda_body_block_on_one_line",
    "keep_loop_body_block_on_one_line",
    "keep_method_body_on_one_line",
    "keep_record_constructor_on_one_line",
    "keep_record_declaration_on_one_line",
    "keep_type_declaration_on_one_line",
];
const SAME_LINE_BODIES: [&str; 5] = [
    "keep_then_statement_on_same_line",
    "keep_else_statement_on_same_line",
    "keep_simple_if_on_one_line",
    "keep_simple_for_body_on_same_line",
    "keep_simple_while_body_on_same_line",
];
const ONE_LINE_NEVER: &str = "one_line_never";
const ONE_LINE_PRESERVE: &str = "one_line_preserve";
const ONE_LINE_JOINS: [&str; 3] = [
    "one_line_if_empty",
    "one_line_if_single_item",
    "one_line_always",
];
const INSERT: &str = "insert";
const DO_NOT_INSERT: &str = "do not insert";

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
    map_wrapping(&mut mapping);
    map_kept_layout(&mut mapping);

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

fn map_kept_layout(mapping: &mut Mapping<'_>) {
    let mut bodies = Vec::new();

    for name in ONE_LINE_BODIES {
        let Some(entry) = mapping.take(&id(name)) else {
            bodies.push((Value::Choice("split"), None));
            continue;
        };
        let text = entry.text().trim();

        if text == ONE_LINE_NEVER {
            bodies.push((Value::Choice("split"), Some(entry)));
        } else if ONE_LINE_JOINS.contains(&text) {
            bodies.push((Value::Choice("join"), Some(entry)));
        } else if text == ONE_LINE_PRESERVE {
            mapping.skip(entry, Reason::PreservesLayout);
        } else {
            mapping.skip(
                entry,
                Reason::Invalid {
                    expected: "one_line_never, one_line_if_empty, one_line_if_single_item, one_line_always or one_line_preserve",
                },
            );
        }
    }

    mapping.put_agreed("java.empty-body", bodies, &Reason::EmptyBodiesDisagree);

    let unbraced = SAME_LINE_BODIES
        .iter()
        .map(|name| {
            let (same_line, entry) = mapping.bool(&id(name), false);

            (
                Value::Choice(if same_line { "same-line" } else { "next-line" }),
                entry,
            )
        })
        .collect();

    mapping.put_agreed(
        "java.unbraced-body",
        unbraced,
        &Reason::UnbracedBodiesDisagree,
    );

    let (joined, _) = mapping.bool(&id("join_wrapped_lines"), true);

    mapping.set("java.keep-chain-breaks", Value::Bool(!joined));

    if let Some(entry) = mapping.take(&id(
        "insert_space_before_opening_brace_in_array_initializer",
    )) {
        match entry.text().trim() {
            INSERT => mapping.set("java.space-before-array-initializer", Value::Bool(true)),

            DO_NOT_INSERT => {
                mapping.set("java.space-before-array-initializer", Value::Bool(false));
            }

            _ => mapping.skip(
                entry,
                Reason::Invalid {
                    expected: "insert or do not insert",
                },
            ),
        }
    } else {
        mapping.set("java.space-before-array-initializer", Value::Bool(true));
    }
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

fn map_wrapping(mapping: &mut Mapping<'_>) {
    let options = WRAPPED_LISTS
        .iter()
        .map(|name| {
            let (value, entry) = mapping.int(&id(name), COMPACT_SPLIT);

            (wrapping(value), entry)
        })
        .collect();

    mapping.put_wrapping(options);
}

fn wrapping(value: i64) -> ListWrap {
    let split = value & SPLIT_MASK;

    if value & !(FORCE | INDENT_MODES | SPLIT_MASK) != 0 {
        ListWrap::Unmapped(Reason::Invalid {
            expected: "an Eclipse alignment of split, force and indentation bits",
        })
    } else if split == NO_SPLIT {
        ListWrap::Unmapped(Reason::NeverWraps)
    } else if value & FORCE != 0 {
        ListWrap::Unmapped(Reason::AlwaysWraps)
    } else if value & INDENT_MODES != 0 {
        ListWrap::Unmapped(Reason::WrapIndentation)
    } else {
        match split {
            COMPACT_SPLIT => ListWrap::Style(Wrapping::Fill),
            ONE_PER_LINE_SPLIT => ListWrap::Style(Wrapping::Chop),
            _ => ListWrap::Unmapped(Reason::WrapStyle),
        }
    }
}
