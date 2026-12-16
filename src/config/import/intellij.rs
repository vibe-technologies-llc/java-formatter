use super::{
    Entry, Imported, ListWrap, Mapping, Origin, Reader, Reason, Shown, Wrapping, elements,
};
use crate::{
    config::schema::{Value, intellij_import_layout, is_identifier},
    error::Result,
    maven::xml::Element,
};

const JAVA: &str = "JAVA";
const DO_NOT_FORCE: i64 = 0;
const FORCE_BRACES_ALWAYS: i64 = 3;
const BRACE_FORCES: [&str; 4] = [
    "IF_BRACE_FORCE",
    "FOR_BRACE_FORCE",
    "WHILE_BRACE_FORCE",
    "DOWHILE_BRACE_FORCE",
];
const CLASS_COUNT_ON_DEMAND: i64 = 5;
const SIMPLE_BODIES: [&str; 4] = [
    "KEEP_SIMPLE_BLOCKS_IN_ONE_LINE",
    "KEEP_SIMPLE_METHODS_IN_ONE_LINE",
    "KEEP_SIMPLE_LAMBDAS_IN_ONE_LINE",
    "KEEP_SIMPLE_CLASSES_IN_ONE_LINE",
];
const OTHER_FILE_TYPES: &str = "file types without settings of their own";
const DO_NOT_WRAP: i64 = 0;
const WRAP_AS_NEEDED: i64 = 1;
const WRAP_ALWAYS: i64 = 2;
const CHOP_DOWN_IF_LONG: i64 = 5;
const WRAPPED_LISTS: [&str; 4] = [
    "CALL_PARAMETERS_WRAP",
    "METHOD_PARAMETERS_WRAP",
    "EXTENDS_LIST_WRAP",
    "THROWS_LIST_WRAP",
];

pub(super) fn import(reader: &Reader<'_>, scheme: &Element) -> Result<Imported> {
    let name = reader.attribute(scheme, "name")?.unwrap_or_default();
    let mut mapping = Mapping::default();

    for option in options(scheme) {
        push(reader, &mut mapping, option, true)?;
    }

    for child in elements(scheme) {
        match child.name.as_str() {
            "option" => {}

            "JavaCodeStyleSettings" => {
                for option in options(child) {
                    push(reader, &mut mapping, option, false)?;
                }
            }

            "codeStyleSettings" => language_section(reader, &mut mapping, child)?,
            other => mapping.skip_section(child, format!("<{other}>"), Reason::OtherSection),
        }
    }

    map_layout(&mut mapping);
    map_blank_lines(&mut mapping);
    map_java(&mut mapping);
    map_kept_layout(&mut mapping);
    map_wrapping(&mut mapping);
    map_imports(reader, &mut mapping)?;
    Ok(mapping.finish(Origin::IntellijScheme { name }, Vec::new()))
}

fn options(element: &Element) -> impl Iterator<Item = &Element> {
    elements(element).filter(|child| child.name == "option")
}

fn push<'a>(
    reader: &Reader<'_>,
    mapping: &mut Mapping<'a>,
    option: &'a Element,
    legacy: bool,
) -> Result<()> {
    let Some(name) = reader.attribute(option, "name")? else {
        mapping.skip_section(option, "<option>".to_owned(), Reason::NoSetting);
        return Ok(());
    };
    let value = reader.attribute(option, "value")?;

    mapping.push(Entry {
        name,
        value,
        element: option,
        legacy,
    });
    Ok(())
}

fn language_section<'a>(
    reader: &Reader<'_>,
    mapping: &mut Mapping<'a>,
    section: &'a Element,
) -> Result<()> {
    let language = reader.attribute(section, "language")?.unwrap_or_default();

    if language != JAVA {
        mapping.skip_section(
            section,
            format!("<codeStyleSettings language={language:?}>"),
            Reason::NotJava { language },
        );
        return Ok(());
    }

    for child in elements(section) {
        match child.name.as_str() {
            "option" => push(reader, mapping, child, false)?,

            "indentOptions" => {
                for option in options(child) {
                    push(reader, mapping, option, false)?;
                }
            }

            other => mapping.skip_section(child, format!("<{other}>"), Reason::NoSetting),
        }
    }
    Ok(())
}

fn map_layout(mapping: &mut Mapping<'_>) {
    let (indent, entry) = mapping.int("INDENT_SIZE", 4);

    mapping.put_int("indent-width", indent, entry);

    let (continuation, entry) = mapping.int("CONTINUATION_INDENT_SIZE", 8);

    mapping.put_int("continuation-width", continuation, entry);

    let (tabs, _) = mapping.bool("USE_TAB_CHARACTER", false);

    mapping.set("use-tabs", Value::Bool(tabs));

    let (tab_size, entry) = mapping.int("TAB_SIZE", 4);

    mapping.covered_if(entry, tab_size, indent, Reason::TabWidth);

    let (margin, entry) = mapping.int("RIGHT_MARGIN", 120);

    mapping.put_int("max-width", margin, entry);

    if let Some(entry) = mapping.take("LINE_SEPARATOR") {
        match entry.text() {
            "\n" => mapping.set("line-ending", Value::Choice("lf")),
            "\r\n" => mapping.set("line-ending", Value::Choice("crlf")),
            _ => mapping.skip(entry, Reason::NoSetting),
        }
    }

    if let Some(entry) = mapping.take("OTHER_INDENT_OPTIONS") {
        mapping.skip(
            entry,
            Reason::NotJava {
                language: OTHER_FILE_TYPES.to_owned(),
            },
        );
    }
}

fn map_blank_lines(mapping: &mut Mapping<'_>) {
    let (code, entry) = mapping.int("KEEP_BLANK_LINES_IN_CODE", 2);

    mapping.put_int("max-blank-lines", code, entry);

    let (declarations, entry) = mapping.int("KEEP_BLANK_LINES_IN_DECLARATIONS", 2);

    mapping.covered_if(
        entry,
        declarations,
        code,
        Reason::Shared {
            key: "max-blank-lines",
            source: "KEEP_BLANK_LINES_IN_CODE".to_owned(),
        },
    );

    let (methods, entry) = mapping.int("BLANK_LINES_AROUND_METHOD", 1);

    mapping.put_int("java.blank-lines-between-members", methods, entry);

    for name in [
        "BLANK_LINES_AROUND_CLASS",
        "BLANK_LINES_AROUND_METHOD_IN_INTERFACE",
    ] {
        let (value, entry) = mapping.int(name, 1);

        mapping.covered_if(
            entry,
            value,
            methods,
            Reason::Shared {
                key: "java.blank-lines-between-members",
                source: "BLANK_LINES_AROUND_METHOD".to_owned(),
            },
        );
    }

    let (header, entry) = mapping.int("BLANK_LINES_AFTER_CLASS_HEADER", 0);

    mapping.put_int("java.blank-lines-after-class-header", header, entry);

    let (end, entry) = mapping.int("BLANK_LINES_BEFORE_CLASS_END", 0);

    mapping.put_int("java.blank-lines-before-class-end", end, entry);

    let (anonymous, entry) = mapping.int("BLANK_LINES_AFTER_ANONYMOUS_CLASS_HEADER", 0);

    mapping.put_int(
        "java.blank-lines-after-anonymous-class-header",
        anonymous,
        entry,
    );
}

fn map_kept_layout(mapping: &mut Mapping<'_>) {
    let bodies = SIMPLE_BODIES
        .iter()
        .map(|name| {
            let (joined, entry) = mapping.bool(name, false);

            (Value::Choice(if joined { "join" } else { "split" }), entry)
        })
        .collect();

    mapping.put_agreed("java.empty-body", bodies, &Reason::EmptyBodiesDisagree);

    let (same_line, _) = mapping.bool("KEEP_CONTROL_STATEMENT_IN_ONE_LINE", true);

    mapping.set(
        "java.unbraced-body",
        Value::Choice(if same_line { "same-line" } else { "next-line" }),
    );

    let (aligned, _) = mapping.bool("ALIGN_MULTILINE_PARAMETERS", true);

    mapping.set("java.align-parameters", Value::Bool(aligned));

    let (records, entry) = mapping.bool("ALIGN_MULTILINE_RECORDS", true);

    mapping.covered_if(
        entry,
        i64::from(records),
        i64::from(aligned),
        Reason::Shared {
            key: "java.align-parameters",
            source: "ALIGN_MULTILINE_PARAMETERS".to_owned(),
        },
    );

    let (kept, _) = mapping.bool("KEEP_LINE_BREAKS", true);

    mapping.set("java.keep-chain-breaks", Value::Bool(kept));

    let (spaced, _) = mapping.bool("SPACE_BEFORE_ARRAY_INITIALIZER_LBRACE", false);

    mapping.set("java.space-before-array-initializer", Value::Bool(spaced));

    let (params, _) = mapping.bool("JD_ALIGN_PARAM_COMMENTS", true);

    mapping.set("java.javadoc-align-tags", Value::Bool(params));

    let (exceptions, entry) = mapping.bool("JD_ALIGN_EXCEPTION_COMMENTS", true);

    mapping.covered_if(
        entry,
        i64::from(exceptions),
        i64::from(params),
        Reason::Shared {
            key: "java.javadoc-align-tags",
            source: "JD_ALIGN_PARAM_COMMENTS".to_owned(),
        },
    );
}

fn map_java<'a>(mapping: &mut Mapping<'a>) {
    let (next_line, _) = mapping.bool("BINARY_OPERATION_SIGN_ON_NEXT_LINE", false);

    mapping.set(
        "java.binary-operator-position",
        Value::Choice(if next_line { "start" } else { "end" }),
    );

    let (indent_cases, _) = mapping.bool("INDENT_CASE_FROM_SWITCH", true);

    mapping.set("java.indent-switch-cases", Value::Bool(indent_cases));

    let (locals, _) = mapping.bool("GENERATE_FINAL_LOCALS", false);

    mapping.set("java.final-locals", Value::Bool(locals));

    let (parameters, _) = mapping.bool("GENERATE_FINAL_PARAMETERS", false);

    mapping.set("java.final-parameters", Value::Bool(parameters));

    let forces: Vec<(i64, Option<Entry<'a>>)> = BRACE_FORCES
        .iter()
        .map(|name| mapping.int(name, DO_NOT_FORCE))
        .collect();

    if forces
        .iter()
        .all(|(force, _)| *force == FORCE_BRACES_ALWAYS)
    {
        mapping.set("java.add-braces", Value::Bool(true));
    } else if forces.iter().all(|(force, _)| *force == DO_NOT_FORCE) {
        mapping.set("java.add-braces", Value::Bool(false));
    } else {
        for entry in forces.into_iter().filter_map(|(_, entry)| entry) {
            mapping.skip(entry, Reason::Braces);
        }
    }
}

fn map_wrapping(mapping: &mut Mapping<'_>) {
    let options = WRAPPED_LISTS
        .iter()
        .map(|name| {
            let (value, entry) = mapping.int(name, DO_NOT_WRAP);

            (wrapping(value), entry)
        })
        .collect();

    mapping.put_wrapping(options);
}

fn wrapping(value: i64) -> ListWrap {
    match value {
        WRAP_AS_NEEDED => ListWrap::Style(Wrapping::Fill),
        CHOP_DOWN_IF_LONG => ListWrap::Style(Wrapping::Chop),
        DO_NOT_WRAP => ListWrap::Unmapped(Reason::NeverWraps),
        WRAP_ALWAYS => ListWrap::Unmapped(Reason::AlwaysWraps),
        _ => ListWrap::Unmapped(Reason::Invalid {
            expected: "0, 1, 2 or 5",
        }),
    }
}

fn map_imports(reader: &Reader<'_>, mapping: &mut Mapping<'_>) -> Result<()> {
    let (threshold, entry) =
        mapping.int("CLASS_COUNT_TO_USE_IMPORT_ON_DEMAND", CLASS_COUNT_ON_DEMAND);

    mapping.put_int("java.wildcard-threshold", threshold, entry);

    if let Some(entry) = mapping.take("NAMES_COUNT_TO_USE_IMPORT_ON_DEMAND") {
        mapping.skip(entry, Reason::StaticImportOnDemand);
    }

    if let Some(entry) = mapping.take("PACKAGES_TO_USE_IMPORT_ON_DEMAND")
        && entry.shown() != Shown::Entries(0)
    {
        mapping.skip(entry, Reason::PackagesOnDemand);
    }

    let (separately, entry) = mapping.bool("LAYOUT_STATIC_IMPORTS_SEPARATELY", true);

    if let Some(entry) = entry.filter(|_| !separately) {
        mapping.skip(entry, Reason::StaticImportsMixed);
    }

    let Some(entry) = mapping.take("IMPORT_LAYOUT_TABLE") else {
        mapping.set("java.import-layout", Value::List(intellij_import_layout()));
        return Ok(());
    };
    let element = entry.element;
    let table = element.child("value").unwrap_or(element);
    let mut layout = Vec::new();
    let mut modules = Vec::new();

    for item in elements(table) {
        match item.name.as_str() {
            "emptyLine" => layout.push(String::new()),

            "package" => {
                let package = reader.attribute(item, "name")?.unwrap_or_default();

                if reader.flag(item, "module")? {
                    modules.push(item);
                    continue;
                }

                if !reader.flag(item, "withSubpackages")? {
                    mapping.skip(entry, Reason::WithoutSubpackages { package });
                    return Ok(());
                }

                if !package.is_empty() && !package.split('.').all(is_identifier) {
                    mapping.skip(entry, Reason::NotAPackage { name: package });
                    return Ok(());
                }

                let pattern = if package.is_empty() {
                    "*".to_owned()
                } else {
                    format!("{package}.*")
                };

                layout.push(if reader.flag(item, "static")? {
                    format!("static {pattern}")
                } else {
                    pattern
                });
            }

            other => {
                mapping.skip(
                    entry,
                    Reason::UnknownLayoutEntry {
                        element: other.to_owned(),
                    },
                );
                return Ok(());
            }
        }
    }

    for module in modules {
        mapping.skip_section(
            module,
            "IMPORT_LAYOUT_TABLE <package module=\"true\">".to_owned(),
            Reason::ModuleImports,
        );
    }

    mapping.set("java.import-layout", Value::List(layout));
    Ok(())
}
