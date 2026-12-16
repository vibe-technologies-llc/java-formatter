use std::{
    env, fs,
    path::{Path, PathBuf},
};

use java_formatter::{
    Error,
    config::{
        ConfigFile, Resolved,
        import::{Imported, Note, Reason, Shown, Skipped, import_file, import_text},
        schema::Value,
    },
};
use similar::TextDiff;

const FIXTURES: [&str; 4] = [
    "intellij-java-google-style.xml",
    "eclipse-java-google-style.xml",
    "codeStyles/Project.xml",
    "codeStyles/codeStyleConfig.xml",
];
const SCHEME_PATH: &str = "/project/scheme.xml";

fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn fixture(relative: &str) -> PathBuf {
    tests_dir().join("fixtures/import-style").join(relative)
}

fn updating() -> bool {
    env::var_os("UPDATE_EXPECT").is_some_and(|value| value == "1")
}

fn compare(expected_path: &Path, actual: &str) -> Option<String> {
    if updating() {
        let parent = expected_path
            .parent()
            .expect("expected files have a parent");

        fs::create_dir_all(parent).expect("the expected tree is writable");
        fs::write(expected_path, actual).expect("the expected file is writable");
    }

    let Ok(expected) = fs::read_to_string(expected_path) else {
        return Some(format!(
            "missing {}; run with UPDATE_EXPECT=1",
            expected_path.display()
        ));
    };

    (expected != actual).then(|| {
        format!(
            "{} differs:\n{}",
            expected_path.display(),
            TextDiff::from_lines(&expected, actual)
                .unified_diff()
                .header("expected", "actual")
        )
    })
}

fn import(text: &str) -> Imported {
    import_text(Path::new(SCHEME_PATH), text).expect("the style imports")
}

fn value<'a>(imported: &'a Imported, key: &str) -> Option<&'a Value> {
    imported
        .values
        .iter()
        .find(|(candidate, _)| *candidate == key)
        .map(|(_, value)| value)
}

fn skipped<'a>(imported: &'a Imported, name: &str) -> Option<&'a Skipped> {
    imported.skipped.iter().find(|skipped| skipped.name == name)
}

fn intellij(java: &str) -> String {
    format!(
        "<code_scheme name=\"Test\" version=\"173\">\n<codeStyleSettings language=\"JAVA\">\n{java}\n</codeStyleSettings>\n</code_scheme>\n"
    )
}

fn intellij_imports(layout: &str) -> String {
    format!(
        "<code_scheme name=\"Test\" version=\"173\">\n<JavaCodeStyleSettings>\n{layout}\n</JavaCodeStyleSettings>\n</code_scheme>\n"
    )
}

fn eclipse(settings: &[(&str, &str)]) -> String {
    let lines = settings
        .iter()
        .map(|(id, value)| {
            format!("<setting id=\"org.eclipse.jdt.core.formatter.{id}\" value=\"{value}\"/>\n")
        })
        .collect::<Vec<_>>()
        .concat();

    format!(
        "<profiles version=\"23\">\n<profile kind=\"CodeFormatterProfile\" name=\"Test\" version=\"23\">\n{lines}</profile>\n</profiles>\n"
    )
}

#[test]
fn fixtures_match_their_expected_output() {
    let expected_root = tests_dir().join("expected/import-style");
    let mut failures = Vec::new();

    for relative in FIXTURES {
        let imported = match import_file(&fixture(relative)) {
            Ok(imported) => imported,

            Err(error) => {
                failures.push(format!("{relative}: {error}"));
                continue;
            }
        };

        failures.extend(compare(
            &expected_root.join(format!("{relative}.toml")),
            &imported.toml(),
        ));
        failures.extend(compare(
            &expected_root.join(format!("{relative}.stderr")),
            &imported.report(),
        ));
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn imported_toml_loads_back_with_the_same_values() {
    for relative in FIXTURES {
        let imported = import_file(&fixture(relative)).expect("the fixture imports");
        let path = Path::new("/project/java-formatter.toml");

        let config = ConfigFile::parse(path, &imported.toml())
            .unwrap_or_else(|error| panic!("{relative}: {error}"));
        let mut resolved = Resolved::defaults();

        resolved.apply(&config.base);

        assert_eq!(
            config.base.values.len(),
            imported.values.len(),
            "{relative}"
        );
        assert!(config.overrides.is_empty(), "{relative}");

        for (key, value) in &imported.values {
            assert_eq!(&resolved.values[key], value, "{relative}: {key}");
        }
    }
}

#[test]
fn project_config_reads_the_scheme_next_to_it() {
    let direct = import_file(&fixture("codeStyles/Project.xml")).expect("the scheme imports");
    let config = import_file(&fixture("codeStyles/codeStyleConfig.xml")).expect("it imports");

    assert_eq!(config.values, direct.values);
    assert_eq!(config.skipped, direct.skipped);
    assert_eq!(
        config.notes,
        vec![Note::ProjectScheme {
            config: "codeStyleConfig.xml".to_owned(),
            scheme: "Project.xml".to_owned(),
        }]
    );
}

#[test]
fn project_config_naming_an_ide_scheme_has_no_settings() {
    let named = "<component name=\"ProjectCodeStyleConfiguration\">\n<state>\n<option name=\"PREFERRED_PROJECT_CODE_STYLE\" value=\"Team\" />\n</state>\n</component>\n";
    let bare = "<component name=\"ProjectCodeStyleConfiguration\">\n<state />\n</component>\n";

    let named = import_text(Path::new(SCHEME_PATH), named).unwrap_err();
    let bare = import_text(Path::new(SCHEME_PATH), bare).unwrap_err();

    assert!(matches!(named, Error::NoProjectCodeStyle { ref scheme, .. } if scheme == "Team"));
    assert!(matches!(bare, Error::NoProjectCodeStyle { ref scheme, .. } if scheme == "Default"));
    assert_eq!(named.code(), "no-project-code-style");
}

#[test]
fn project_config_without_its_scheme_is_an_io_error() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let path = dir.path().join("codeStyleConfig.xml");

    fs::write(
        &path,
        "<component name=\"ProjectCodeStyleConfiguration\">\n<state>\n<option name=\"USE_PER_PROJECT_SETTINGS\" value=\"true\" />\n</state>\n</component>\n",
    )
    .expect("the directory is writable");

    let error = import_file(&path).unwrap_err();

    assert!(matches!(error, Error::Io { ref path, .. } if path.ends_with("Project.xml")));
}

#[test]
fn other_files_are_refused() {
    let malformed = import_text(
        Path::new(SCHEME_PATH),
        "<code_scheme><option></code_scheme>",
    );
    let pom = import_text(Path::new(SCHEME_PATH), "<project><modelVersion/></project>");
    let empty = import_text(Path::new(SCHEME_PATH), "");
    let cleanup = import_text(
        Path::new(SCHEME_PATH),
        "<profiles><profile kind=\"CleanUpProfile\" name=\"C\"/></profiles>",
    );

    assert!(matches!(malformed, Err(Error::XmlSyntax { .. })));
    assert!(
        matches!(pom, Err(Error::UnknownCodeStyle { root: Some(ref root), .. }) if root == "project")
    );
    assert!(matches!(
        empty,
        Err(Error::UnknownCodeStyle { root: None, .. })
    ));
    assert!(matches!(cleanup, Err(Error::NoEclipseProfile { .. })));
}

#[test]
fn absent_intellij_options_take_intellij_defaults() {
    let imported = import("<code_scheme name=\"Empty\" version=\"173\" />");

    assert_eq!(value(&imported, "max-width"), Some(&Value::Int(120)));
    assert_eq!(value(&imported, "max-blank-lines"), Some(&Value::Int(2)));
    assert_eq!(
        value(&imported, "java.add-braces"),
        Some(&Value::Bool(false))
    );
    assert_eq!(value(&imported, "line-ending"), None);
    assert_eq!(imported.skipped, Vec::<Skipped>::new());
}

#[test]
fn intellij_values_outside_a_range_or_unreadable_are_skipped() {
    let imported = import(&intellij(
        "<option name=\"RIGHT_MARGIN\" value=\"5000\" />\n<option name=\"KEEP_BLANK_LINES_IN_CODE\" value=\"many\" />",
    ));

    assert_eq!(value(&imported, "max-width"), None);
    assert_eq!(value(&imported, "max-blank-lines"), Some(&Value::Int(2)));
    assert!(matches!(
        skipped(&imported, "RIGHT_MARGIN").map(|skipped| &skipped.reason),
        Some(Reason::OutOfRange {
            key: "max-width",
            value: 5000,
            ..
        })
    ));
    assert!(matches!(
        skipped(&imported, "KEEP_BLANK_LINES_IN_CODE").map(|skipped| &skipped.reason),
        Some(Reason::Invalid { .. })
    ));
}

#[test]
fn intellij_settings_that_disagree_with_a_shared_key_are_skipped() {
    let imported = import(&intellij(
        "<option name=\"KEEP_BLANK_LINES_IN_DECLARATIONS\" value=\"3\" />\n<option name=\"BLANK_LINES_AROUND_CLASS\" value=\"1\" />\n<option name=\"IF_BRACE_FORCE\" value=\"3\" />\n<option name=\"FOR_BRACE_FORCE\" value=\"1\" />\n<indentOptions>\n<option name=\"USE_TAB_CHARACTER\" value=\"true\" />\n<option name=\"TAB_SIZE\" value=\"8\" />\n</indentOptions>",
    ));

    assert!(matches!(
        skipped(&imported, "KEEP_BLANK_LINES_IN_DECLARATIONS").map(|skipped| &skipped.reason),
        Some(Reason::Shared {
            key: "max-blank-lines",
            ..
        })
    ));
    assert_eq!(skipped(&imported, "BLANK_LINES_AROUND_CLASS"), None);
    assert_eq!(
        skipped(&imported, "IF_BRACE_FORCE").map(|skipped| &skipped.reason),
        Some(&Reason::Braces)
    );
    assert_eq!(
        skipped(&imported, "FOR_BRACE_FORCE").map(|skipped| &skipped.reason),
        Some(&Reason::Braces)
    );
    assert_eq!(value(&imported, "java.add-braces"), None);
    assert_eq!(
        skipped(&imported, "TAB_SIZE").map(|skipped| &skipped.reason),
        Some(&Reason::TabWidth)
    );
    assert_eq!(value(&imported, "use-tabs"), Some(&Value::Bool(true)));
}

#[test]
fn intellij_list_wrapping_maps_when_the_lists_agree() {
    let chopped = import(&intellij(
        "<option name=\"CALL_PARAMETERS_WRAP\" value=\"5\" />\n<option name=\"METHOD_PARAMETERS_WRAP\" value=\"5\" />\n<option name=\"EXTENDS_LIST_WRAP\" value=\"0\" />\n<option name=\"THROWS_LIST_WRAP\" value=\"2\" />",
    ));
    let disagreeing = import(&intellij(
        "<option name=\"CALL_PARAMETERS_WRAP\" value=\"1\" />\n<option name=\"METHOD_PARAMETERS_WRAP\" value=\"5\" />\n<option name=\"THROWS_LIST_WRAP\" value=\"3\" />",
    ));

    assert_eq!(
        value(&chopped, "java.argument-wrapping"),
        Some(&Value::Choice("chop"))
    );
    assert_eq!(
        skipped(&chopped, "EXTENDS_LIST_WRAP").map(|skipped| &skipped.reason),
        Some(&Reason::NeverWraps)
    );
    assert_eq!(
        skipped(&chopped, "THROWS_LIST_WRAP").map(|skipped| &skipped.reason),
        Some(&Reason::AlwaysWraps)
    );
    assert_eq!(skipped(&chopped, "CALL_PARAMETERS_WRAP"), None);

    assert_eq!(value(&disagreeing, "java.argument-wrapping"), None);
    assert_eq!(
        disagreeing
            .skipped
            .iter()
            .map(|skipped| (skipped.name.as_str(), &skipped.reason))
            .collect::<Vec<_>>(),
        vec![
            ("CALL_PARAMETERS_WRAP", &Reason::WrappingDisagrees),
            ("METHOD_PARAMETERS_WRAP", &Reason::WrappingDisagrees),
            (
                "THROWS_LIST_WRAP",
                &Reason::Invalid {
                    expected: "0, 1, 2 or 5"
                }
            ),
        ]
    );
}

#[test]
fn the_intellij_class_count_becomes_the_wildcard_threshold() {
    let imported = import(&intellij_imports(
        "<option name=\"CLASS_COUNT_TO_USE_IMPORT_ON_DEMAND\" value=\"3\" />\n<option name=\"NAMES_COUNT_TO_USE_IMPORT_ON_DEMAND\" value=\"2\" />\n<option name=\"PACKAGES_TO_USE_IMPORT_ON_DEMAND\"><value>\n<package name=\"java.awt\" withSubpackages=\"false\" static=\"false\" />\n</value></option>",
    ));
    let empty = import(&intellij_imports(
        "<option name=\"CLASS_COUNT_TO_USE_IMPORT_ON_DEMAND\" value=\"0\" />\n<option name=\"PACKAGES_TO_USE_IMPORT_ON_DEMAND\"><value /></option>",
    ));
    let absent = import("<code_scheme name=\"Empty\" version=\"173\" />");

    assert_eq!(
        value(&imported, "java.wildcard-threshold"),
        Some(&Value::Int(3))
    );
    assert_eq!(
        skipped(&imported, "NAMES_COUNT_TO_USE_IMPORT_ON_DEMAND").map(|skipped| &skipped.reason),
        Some(&Reason::StaticImportOnDemand)
    );
    assert_eq!(
        skipped(&imported, "PACKAGES_TO_USE_IMPORT_ON_DEMAND").map(|skipped| &skipped.reason),
        Some(&Reason::PackagesOnDemand)
    );
    assert_eq!(value(&empty, "java.wildcard-threshold"), None);
    assert!(matches!(
        skipped(&empty, "CLASS_COUNT_TO_USE_IMPORT_ON_DEMAND").map(|skipped| &skipped.reason),
        Some(Reason::OutOfRange {
            key: "java.wildcard-threshold",
            value: 0,
            ..
        })
    ));
    assert_eq!(skipped(&empty, "PACKAGES_TO_USE_IMPORT_ON_DEMAND"), None);
    assert_eq!(
        value(&absent, "java.wildcard-threshold"),
        Some(&Value::Int(5))
    );
}

#[test]
fn intellij_import_layouts_map_to_patterns() {
    let imported = import(&intellij_imports(
        "<option name=\"IMPORT_LAYOUT_TABLE\"><value>\n<package name=\"\" withSubpackages=\"true\" static=\"true\" />\n<package name=\"com.example\" withSubpackages=\"true\" static=\"true\" />\n<emptyLine />\n<package name=\"\" withSubpackages=\"true\" static=\"false\" />\n</value></option>\n<option name=\"LAYOUT_STATIC_IMPORTS_SEPARATELY\" value=\"false\" />",
    ));

    assert_eq!(
        value(&imported, "java.import-layout"),
        Some(&Value::List(vec![
            "static *".to_owned(),
            "static com.example.*".to_owned(),
            String::new(),
            "*".to_owned(),
        ]))
    );
    assert_eq!(
        skipped(&imported, "LAYOUT_STATIC_IMPORTS_SEPARATELY").map(|skipped| &skipped.reason),
        Some(&Reason::StaticImportsMixed)
    );
}

#[test]
fn intellij_import_layouts_without_subpackages_are_skipped_whole() {
    let imported = import(&intellij_imports(
        "<option name=\"IMPORT_LAYOUT_TABLE\"><value>\n<package name=\"javax\" withSubpackages=\"false\" static=\"false\" />\n<package name=\"\" withSubpackages=\"true\" static=\"false\" />\n</value></option>",
    ));
    let quoted = import(&intellij_imports(
        "<option name=\"IMPORT_LAYOUT_TABLE\"><value>\n<package name=\"a&quot;b\" withSubpackages=\"true\" static=\"false\" />\n</value></option>",
    ));

    assert_eq!(value(&imported, "java.import-layout"), None);
    assert_eq!(
        skipped(&imported, "IMPORT_LAYOUT_TABLE"),
        Some(&Skipped {
            name: "IMPORT_LAYOUT_TABLE".to_owned(),
            value: Shown::Entries(2),
            reason: Reason::WithoutSubpackages {
                package: "javax".to_owned()
            },
        })
    );
    assert_eq!(value(&quoted, "java.import-layout"), None);
    assert_eq!(
        skipped(&quoted, "IMPORT_LAYOUT_TABLE").map(|skipped| &skipped.reason),
        Some(&Reason::NotAPackage {
            name: "a\"b".to_owned()
        })
    );
}

#[test]
fn eclipse_indentation_follows_the_tab_policy() {
    let spaces = import(&eclipse(&[
        ("tabulation.char", "space"),
        ("tabulation.size", "3"),
        ("indentation.size", "3"),
        ("continuation_indentation", "2"),
    ]));
    let mixed = import(&eclipse(&[
        ("tabulation.char", "mixed"),
        ("tabulation.size", "8"),
        ("indentation.size", "4"),
    ]));
    let defaults = import(&eclipse(&[]));

    assert_eq!(value(&spaces, "indent-width"), Some(&Value::Int(3)));
    assert_eq!(value(&spaces, "continuation-width"), Some(&Value::Int(6)));
    assert_eq!(value(&spaces, "use-tabs"), Some(&Value::Bool(false)));
    assert_eq!(spaces.skipped, Vec::<Skipped>::new());

    assert_eq!(value(&mixed, "indent-width"), Some(&Value::Int(4)));
    assert_eq!(value(&mixed, "use-tabs"), None);
    assert_eq!(
        skipped(&mixed, "org.eclipse.jdt.core.formatter.tabulation.char")
            .map(|skipped| &skipped.reason),
        Some(&Reason::MixedIndentation)
    );
    assert_eq!(
        skipped(&mixed, "org.eclipse.jdt.core.formatter.tabulation.size")
            .map(|skipped| &skipped.reason),
        Some(&Reason::TabWidth)
    );

    assert_eq!(value(&defaults, "use-tabs"), Some(&Value::Bool(true)));
    assert_eq!(value(&defaults, "indent-width"), Some(&Value::Int(4)));
    assert_eq!(value(&defaults, "continuation-width"), Some(&Value::Int(8)));
    assert_eq!(value(&defaults, "max-width"), Some(&Value::Int(120)));
}

#[test]
fn eclipse_continuation_outside_the_range_is_skipped() {
    let imported = import(&eclipse(&[
        ("tabulation.char", "space"),
        ("tabulation.size", "8"),
        ("continuation_indentation", "5"),
    ]));

    assert_eq!(value(&imported, "continuation-width"), None);
    assert!(matches!(
        skipped(
            &imported,
            "org.eclipse.jdt.core.formatter.continuation_indentation"
        )
        .map(|skipped| &skipped.reason),
        Some(Reason::OutOfRange {
            key: "continuation-width",
            value: 40,
            ..
        })
    ));
}

#[test]
fn intellij_kept_layout_options_map_to_their_keys() {
    let imported = import(&intellij(
        "<option name=\"KEEP_SIMPLE_METHODS_IN_ONE_LINE\" value=\"true\" />\n<option name=\"KEEP_SIMPLE_CLASSES_IN_ONE_LINE\" value=\"true\" />\n<option name=\"KEEP_SIMPLE_BLOCKS_IN_ONE_LINE\" value=\"true\" />\n<option name=\"KEEP_SIMPLE_LAMBDAS_IN_ONE_LINE\" value=\"true\" />\n<option name=\"KEEP_CONTROL_STATEMENT_IN_ONE_LINE\" value=\"false\" />\n<option name=\"ALIGN_MULTILINE_PARAMETERS\" value=\"false\" />\n<option name=\"ALIGN_MULTILINE_RECORDS\" value=\"true\" />\n<option name=\"KEEP_LINE_BREAKS\" value=\"false\" />\n<option name=\"SPACE_BEFORE_ARRAY_INITIALIZER_LBRACE\" value=\"true\" />\n<option name=\"BLANK_LINES_AFTER_ANONYMOUS_CLASS_HEADER\" value=\"1\" />",
    ));
    let defaults = import(&intellij(""));
    let disagreeing = import(&intellij(
        "<option name=\"KEEP_SIMPLE_METHODS_IN_ONE_LINE\" value=\"true\" />",
    ));

    assert_eq!(
        value(&imported, "java.empty-body"),
        Some(&Value::Choice("join"))
    );
    assert_eq!(
        value(&imported, "java.unbraced-body"),
        Some(&Value::Choice("next-line"))
    );
    assert_eq!(
        value(&imported, "java.align-parameters"),
        Some(&Value::Bool(false))
    );
    assert!(matches!(
        skipped(&imported, "ALIGN_MULTILINE_RECORDS").map(|skipped| &skipped.reason),
        Some(Reason::Shared {
            key: "java.align-parameters",
            ..
        })
    ));
    assert_eq!(
        value(&imported, "java.keep-chain-breaks"),
        Some(&Value::Bool(false))
    );
    assert_eq!(
        value(&imported, "java.space-before-array-initializer"),
        Some(&Value::Bool(true))
    );
    assert_eq!(
        value(&imported, "java.blank-lines-after-anonymous-class-header"),
        Some(&Value::Int(1))
    );

    assert_eq!(
        value(&defaults, "java.empty-body"),
        Some(&Value::Choice("split"))
    );
    assert_eq!(
        value(&defaults, "java.unbraced-body"),
        Some(&Value::Choice("same-line"))
    );
    assert_eq!(
        value(&defaults, "java.javadoc-align-tags"),
        Some(&Value::Bool(true))
    );

    assert_eq!(value(&disagreeing, "java.empty-body"), None);
    assert_eq!(
        skipped(&disagreeing, "KEEP_SIMPLE_METHODS_IN_ONE_LINE").map(|skipped| &skipped.reason),
        Some(&Reason::EmptyBodiesDisagree)
    );
}

#[test]
fn eclipse_kept_layout_options_must_agree() {
    let agreeing = import(&eclipse(&[
        ("keep_method_body_on_one_line", "one_line_if_empty"),
        ("keep_type_declaration_on_one_line", "one_line_always"),
        ("keep_code_block_on_one_line", "one_line_if_empty"),
        ("keep_lambda_body_block_on_one_line", "one_line_if_empty"),
        (
            "keep_anonymous_type_declaration_on_one_line",
            "one_line_if_empty",
        ),
        ("keep_enum_declaration_on_one_line", "one_line_if_empty"),
        (
            "keep_annotation_declaration_on_one_line",
            "one_line_if_empty",
        ),
        ("keep_if_then_body_block_on_one_line", "one_line_if_empty"),
        ("keep_loop_body_block_on_one_line", "one_line_if_empty"),
        ("keep_record_constructor_on_one_line", "one_line_if_empty"),
        (
            "keep_record_declaration_on_one_line",
            "one_line_if_single_item",
        ),
        ("keep_then_statement_on_same_line", "true"),
        ("keep_else_statement_on_same_line", "true"),
        ("keep_simple_if_on_one_line", "true"),
        ("keep_simple_for_body_on_same_line", "true"),
        ("keep_simple_while_body_on_same_line", "true"),
        ("join_wrapped_lines", "false"),
        (
            "insert_space_before_opening_brace_in_array_initializer",
            "do not insert",
        ),
    ]));
    let disagreeing = import(&eclipse(&[
        ("keep_method_body_on_one_line", "one_line_if_empty"),
        ("keep_code_block_on_one_line", "one_line_preserve"),
        ("keep_then_statement_on_same_line", "true"),
    ]));

    assert_eq!(
        value(&agreeing, "java.empty-body"),
        Some(&Value::Choice("join"))
    );
    assert_eq!(
        value(&agreeing, "java.unbraced-body"),
        Some(&Value::Choice("same-line"))
    );
    assert_eq!(
        value(&agreeing, "java.keep-chain-breaks"),
        Some(&Value::Bool(true))
    );
    assert_eq!(
        value(&agreeing, "java.space-before-array-initializer"),
        Some(&Value::Bool(false))
    );
    assert_eq!(agreeing.skipped, Vec::new());

    assert_eq!(value(&disagreeing, "java.empty-body"), None);
    assert_eq!(value(&disagreeing, "java.unbraced-body"), None);
    assert_eq!(
        disagreeing
            .skipped
            .iter()
            .map(|skipped| (skipped.name.as_str(), &skipped.reason))
            .collect::<Vec<_>>(),
        vec![
            (
                "org.eclipse.jdt.core.formatter.keep_method_body_on_one_line",
                &Reason::EmptyBodiesDisagree
            ),
            (
                "org.eclipse.jdt.core.formatter.keep_code_block_on_one_line",
                &Reason::PreservesLayout
            ),
            (
                "org.eclipse.jdt.core.formatter.keep_then_statement_on_same_line",
                &Reason::UnbracedBodiesDisagree
            ),
        ]
    );
}

#[test]
fn eclipse_operator_positions_must_agree() {
    let agreeing = import(&eclipse(&[
        ("wrap_before_binary_operator", "true"),
        ("wrap_before_shift_operator", "false"),
        ("wrap_before_relational_operator", "false"),
        ("wrap_before_multiplicative_operator", "false"),
        ("wrap_before_additive_operator", "false"),
        ("wrap_before_string_concatenation", "false"),
        ("wrap_before_bitwise_operator", "false"),
        ("wrap_before_logical_operator", "false"),
    ]));
    let disagreeing = import(&eclipse(&[
        ("wrap_before_binary_operator", "false"),
        ("wrap_before_relational_operator", "true"),
    ]));

    assert_eq!(
        value(&agreeing, "java.binary-operator-position"),
        Some(&Value::Choice("end"))
    );
    assert_eq!(
        skipped(
            &agreeing,
            "org.eclipse.jdt.core.formatter.wrap_before_binary_operator"
        )
        .map(|skipped| &skipped.reason),
        Some(&Reason::SupersededByOperators)
    );
    assert_eq!(agreeing.skipped.len(), 1);

    assert_eq!(value(&disagreeing, "java.binary-operator-position"), None);
    assert_eq!(
        disagreeing
            .skipped
            .iter()
            .map(|skipped| &skipped.reason)
            .collect::<Vec<_>>(),
        vec![&Reason::OperatorsDisagree, &Reason::OperatorsDisagree]
    );
}

#[test]
fn eclipse_list_wrapping_maps_confirmed_alignments_only() {
    let lists = [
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
    let chopped: Vec<(&str, &str)> = lists.iter().map(|list| (*list, "48")).collect();
    let mut unmapped = chopped.clone();

    unmapped[0].1 = "0";
    unmapped[1].1 = "49";
    unmapped[2].1 = "52";
    unmapped[3].1 = "80";
    unmapped[4].1 = "1024";

    let defaults = import(&eclipse(&[]));
    let chopped = import(&eclipse(&chopped));
    let unmapped = import(&eclipse(&unmapped));
    let disagreeing = import(&eclipse(&[(lists[0], "48")]));
    let reason = |imported: &Imported, list: &str| {
        skipped(imported, &format!("org.eclipse.jdt.core.formatter.{list}"))
            .map(|skipped| skipped.reason.clone())
    };

    assert_eq!(
        value(&defaults, "java.argument-wrapping"),
        Some(&Value::Choice("fill"))
    );
    assert_eq!(
        value(&chopped, "java.argument-wrapping"),
        Some(&Value::Choice("chop"))
    );
    assert_eq!(chopped.skipped, Vec::<Skipped>::new());

    assert_eq!(
        value(&unmapped, "java.argument-wrapping"),
        Some(&Value::Choice("chop"))
    );
    assert_eq!(reason(&unmapped, lists[0]), Some(Reason::NeverWraps));
    assert_eq!(reason(&unmapped, lists[1]), Some(Reason::AlwaysWraps));
    assert_eq!(reason(&unmapped, lists[2]), Some(Reason::WrapIndentation));
    assert_eq!(reason(&unmapped, lists[3]), Some(Reason::WrapStyle));
    assert!(matches!(
        reason(&unmapped, lists[4]),
        Some(Reason::Invalid { .. })
    ));

    assert_eq!(value(&disagreeing, "java.argument-wrapping"), None);
    assert_eq!(
        reason(&disagreeing, lists[0]),
        Some(Reason::WrappingDisagrees)
    );
}

#[test]
fn eclipse_takes_the_first_formatter_profile_and_the_last_repeat() {
    let text = "<profiles version=\"23\">\n<profile kind=\"CleanUpProfile\" name=\"Cleanup\" version=\"2\"/>\n<profile kind=\"CodeFormatterProfile\" name=\"First\" version=\"23\">\n<setting id=\"org.eclipse.jdt.core.formatter.lineSplit\" value=\"80\"/>\n<setting id=\"org.eclipse.jdt.core.formatter.lineSplit\" value=\"90\"/>\n</profile>\n<profile kind=\"CodeFormatterProfile\" name=\"Second\" version=\"23\"/>\n</profiles>\n";

    let imported = import(text);

    assert_eq!(value(&imported, "max-width"), Some(&Value::Int(90)));
    assert_eq!(
        imported.notes,
        vec![Note::FirstProfile {
            name: "First".to_owned(),
            count: 2,
        }]
    );
    assert_eq!(
        imported.skipped,
        vec![Skipped {
            name: "org.eclipse.jdt.core.formatter.lineSplit".to_owned(),
            value: Shown::Text("80".to_owned()),
            reason: Reason::Repeated,
        }]
    );
    assert!(imported.toml().contains("Eclipse profile \"First\""));
}
