use std::{fs, path::Path, process};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const UNFORMATTED: &str = "class A {\n  void run() { int x=1; }\n}\n";
const FORMATTED: &str = "class A {\n\n    void run() {\n        int x = 1;\n    }\n}\n";
const LONG_LINE: &str =
    "class A {\n\n    void run() {\n        call(alpha, bravo, charlie, delta);\n    }\n}\n";

const COLUMN: &str = "package lib;\n\npublic @interface Column {\n    String name();\n\n    boolean nullable() default true;\n}\n";
const ENTITY: &str = "package app;\n\nimport lib.Column;\n\nclass Entity {\n\n    @Column(nullable = false, name = \"id\")\n    long id;\n}\n";
const SORTED_ENTITY: &str = "package app;\n\nimport lib.Column;\n\nclass Entity {\n\n    @Column(name = \"id\", nullable = false)\n    long id;\n}\n";
const SORT_ELEMENTS: &str = "[java]\nsort-annotation-elements = true\n";

#[path = "support/classes.rs"]
mod classes;

struct Sandbox {
    dir: TempDir,
}

impl Sandbox {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("a temporary directory"),
        }
    }

    fn path(&self, relative: &str) -> std::path::PathBuf {
        self.dir.path().join(relative)
    }

    fn write(&self, relative: &str, contents: &str) -> &Self {
        let path = self.path(relative);

        fs::create_dir_all(path.parent().expect("files have parents"))
            .expect("the sandbox is writable");
        fs::write(path, contents).expect("the sandbox is writable");
        self
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).expect("the file exists")
    }

    fn command(&self) -> Command {
        let mut command = Command::cargo_bin("java-formatter").expect("the binary is built");
        let home = self.path("home");

        command
            .current_dir(self.dir.path())
            .env_clear()
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .arg("--color")
            .arg("never");
        command
    }
}

impl Sandbox {
    fn git(&self, args: &[&str]) -> &Self {
        let status = process::Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(self.dir.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdout(process::Stdio::null())
            .status()
            .expect("git is installed");

        assert!(status.success(), "git {args:?} failed");
        self
    }

    fn commit_all(&self, message: &str) -> &Self {
        self.git(&["add", "-A"]).git(&["commit", "-m", message])
    }

    fn repository(&self) -> &Self {
        self.git(&["init"])
    }

    fn git_command(&self) -> Command {
        let mut command = self.command();

        command
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
    }
}

fn first_body_indent(text: &str) -> usize {
    text.lines()
        .skip(1)
        .find(|line| !line.trim().is_empty())
        .map_or(0, |line| line.len() - line.trim_start().len())
}

#[test]
fn check_reports_files_that_would_change() {
    let sandbox = Sandbox::new();

    sandbox
        .write("A.java", UNFORMATTED)
        .write("B.java", FORMATTED);

    sandbox
        .command()
        .args(["--check", "."])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("Would reformat").and(predicate::str::contains("A.java")))
        .stdout(predicate::str::contains("B.java").not());

    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
}

#[test]
fn check_passes_on_formatted_files() {
    let sandbox = Sandbox::new();

    sandbox.write("B.java", FORMATTED);

    sandbox.command().arg("--check").assert().code(0);
}

#[test]
fn diff_prints_a_unified_diff_without_writing() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", UNFORMATTED);

    sandbox
        .command()
        .arg("--diff")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("+        int x = 1;"));

    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
}

#[test]
fn write_mode_rewrites_files_in_place() {
    let sandbox = Sandbox::new();

    sandbox.write("src/A.java", UNFORMATTED);

    sandbox.command().arg("src").assert().code(0);

    assert_eq!(sandbox.read("src/A.java"), FORMATTED);
}

#[test]
fn stdin_formats_to_stdout() {
    let sandbox = Sandbox::new();

    sandbox
        .command()
        .args(["--stdin", "--stdin-filepath", "A.java"])
        .write_stdin(UNFORMATTED)
        .assert()
        .code(0)
        .stdout(FORMATTED);
}

const CONTROL_SOURCE: &str = "class A {\n  String s = \"\u{1b}[31m\u{4}\"; // \u{1b}[0m\u{4}\n  void run() { int x=1; }\n}\n";
const CONTROL_FORMATTED: &str = "class A {\n\n    String s = \"\u{1b}[31m\u{4}\"; // \u{1b}[0m\u{4}\n\n    void run() {\n        int x = 1;\n    }\n}\n";

#[test]
fn stdin_keeps_control_characters_with_colour_never() {
    let sandbox = Sandbox::new();

    sandbox
        .command()
        .args(["--stdin", "--stdin-filepath", "A.java"])
        .write_stdin(CONTROL_SOURCE)
        .assert()
        .code(0)
        .stdout(CONTROL_FORMATTED);
}

#[test]
fn stdin_keeps_control_characters_when_stdout_is_not_a_terminal() {
    let sandbox = Sandbox::new();
    let home = sandbox.path("home");

    Command::cargo_bin("java-formatter")
        .expect("the binary is built")
        .current_dir(sandbox.dir.path())
        .env_clear()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .args(["--stdin", "--stdin-filepath", "A.java"])
        .write_stdin(CONTROL_SOURCE)
        .assert()
        .code(0)
        .stdout(CONTROL_FORMATTED);
}

#[test]
fn stdin_diff_keeps_control_characters_in_source_lines() {
    let sandbox = Sandbox::new();

    sandbox
        .command()
        .args(["--stdin", "--diff", "--stdin-filepath", "A.java"])
        .write_stdin(CONTROL_SOURCE)
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "+    String s = \"\u{1b}[31m\u{4}\"; // \u{1b}[0m\u{4}\n",
        ));
}

#[test]
fn syntax_errors_exit_with_two_and_leave_the_file() {
    let sandbox = Sandbox::new();

    sandbox.write("Broken.java", "class Broken { void f( }\n");

    sandbox
        .command()
        .arg(".")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Broken.java"));

    assert_eq!(sandbox.read("Broken.java"), "class Broken { void f( }\n");
}

#[test]
fn the_global_config_applies_everywhere() {
    let sandbox = Sandbox::new();

    sandbox
        .write(
            "home/.config/java-formatter/config.toml",
            "indent-width = 2\ncontinuation-width = 4\n",
        )
        .write("A.java", UNFORMATTED);

    sandbox.command().arg(".").assert().code(0);

    assert_eq!(first_body_indent(&sandbox.read("A.java")), 2);
}

#[test]
fn nested_project_configs_layer_from_the_root_down() {
    let sandbox = Sandbox::new();

    sandbox
        .write(
            "home/.config/java-formatter/config.toml",
            "indent-width = 8\n",
        )
        .write("project/java-formatter.toml", "indent-width = 2\n")
        .write("project/sub/.java-formatter.toml", "max-width = 30\n")
        .write("project/sub/A.java", LONG_LINE);

    sandbox.command().arg("project").assert().code(0);

    let formatted = sandbox.read("project/sub/A.java");

    assert_eq!(first_body_indent(&formatted), 2);
    assert!(
        formatted.lines().all(|line| line.len() <= 30),
        "{formatted}"
    );
}

#[test]
fn root_stops_the_upward_search() {
    let sandbox = Sandbox::new();

    sandbox
        .write("java-formatter.toml", "indent-width = 8\n")
        .write("project/java-formatter.toml", "root = true\n")
        .write("project/A.java", UNFORMATTED);

    sandbox.command().arg("project").assert().code(0);

    assert_eq!(sandbox.read("project/A.java"), FORMATTED);
}

#[test]
fn overrides_apply_to_matching_paths_only() {
    let sandbox = Sandbox::new();

    sandbox
        .write(
            "java-formatter.toml",
            "[[overrides]]\nfiles = [\"src/test/**\"]\nindent-width = 2\n",
        )
        .write("src/main/A.java", UNFORMATTED)
        .write("src/test/A.java", UNFORMATTED);

    sandbox.command().arg(".").assert().code(0);

    assert_eq!(first_body_indent(&sandbox.read("src/main/A.java")), 4);
    assert_eq!(first_body_indent(&sandbox.read("src/test/A.java")), 2);
}

#[test]
fn editorconfig_sets_the_indentation() {
    let sandbox = Sandbox::new();

    sandbox
        .write(
            ".editorconfig",
            "root = true\n\n[*.java]\nindent_style = space\nindent_size = 3\n",
        )
        .write("A.java", UNFORMATTED);

    sandbox.command().arg(".").assert().code(0);

    assert_eq!(first_body_indent(&sandbox.read("A.java")), 3);
}

#[test]
fn environment_beats_files_and_the_command_line_beats_both() {
    let sandbox = Sandbox::new();

    sandbox
        .write("java-formatter.toml", "indent-width = 2\n")
        .write("A.java", UNFORMATTED);

    sandbox
        .command()
        .env("JAVA_FORMATTER_INDENT_WIDTH", "3")
        .arg(".")
        .assert()
        .code(0);

    assert_eq!(first_body_indent(&sandbox.read("A.java")), 3);

    sandbox
        .command()
        .env("JAVA_FORMATTER_INDENT_WIDTH", "3")
        .args(["--set", "indent-width=5", "."])
        .assert()
        .code(0);

    assert_eq!(first_body_indent(&sandbox.read("A.java")), 5);
}

#[test]
fn no_config_ignores_every_file() {
    let sandbox = Sandbox::new();

    sandbox
        .write(
            "home/.config/java-formatter/config.toml",
            "indent-width = 2\n",
        )
        .write("java-formatter.toml", "indent-width = 3\n")
        .write("A.java", UNFORMATTED);

    sandbox
        .command()
        .args(["--no-config", "."])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("A.java"), FORMATTED);
}

#[test]
fn print_config_names_where_each_value_came_from() {
    let sandbox = Sandbox::new();

    sandbox.write("java-formatter.toml", "[java]\nfinal-locals = true\n");

    sandbox
        .command()
        .args(["--set", "max-width=100", "--print-config", "A.java"])
        .assert()
        .code(0)
        .stdout(
            predicate::str::contains("java.final-locals = true")
                .and(predicate::str::contains("java-formatter.toml")),
        )
        .stdout(predicate::str::contains("max-width = 100  # command line"))
        .stdout(predicate::str::contains("indent-width = 4  # default"));
}

#[test]
fn unknown_settings_suggest_the_closest_key() {
    let sandbox = Sandbox::new();

    sandbox
        .write("java-formatter.toml", "[java]\nfinal-local = true\n")
        .write("A.java", FORMATTED);

    sandbox
        .command()
        .arg(".")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("did you mean `java.final-locals`"));
}

#[test]
fn ignore_files_are_honoured_unless_disabled() {
    let sandbox = Sandbox::new();

    sandbox
        .write(".java-formatter-ignore", "generated/\n")
        .write(".gitignore", "build/\n")
        .write("generated/A.java", UNFORMATTED)
        .write("build/A.java", UNFORMATTED)
        .write("src/A.java", UNFORMATTED);

    sandbox.command().arg(".").assert().code(0);

    assert_eq!(sandbox.read("src/A.java"), FORMATTED);
    assert_eq!(sandbox.read("generated/A.java"), UNFORMATTED);
    assert_eq!(sandbox.read("build/A.java"), UNFORMATTED);

    sandbox
        .command()
        .args(["--no-ignore", "."])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("generated/A.java"), FORMATTED);
    assert_eq!(sandbox.read("build/A.java"), FORMATTED);
}

#[test]
fn json_messages_carry_paths_and_statuses() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", UNFORMATTED);

    sandbox
        .command()
        .args(["--check", "--message-format", "json", "."])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("\"status\":\"would-reformat\""));
}

#[test]
fn build_files_are_formatted_alongside_java() {
    let sandbox = Sandbox::new();

    sandbox
        .write("build.gradle.kts", "plugins {\n`java-library`\n}\n")
        .write(
            "pom.xml",
            "<project><modelVersion>4.0.0</modelVersion></project>\n",
        );

    sandbox.command().arg(".").assert().code(0);

    assert_eq!(
        sandbox.read("build.gradle.kts"),
        "plugins {\n    `java-library`\n}\n"
    );
    assert!(
        sandbox
            .read("pom.xml")
            .contains("\n    <modelVersion>4.0.0</modelVersion>\n")
    );
}

#[test]
fn parallel_and_serial_runs_produce_the_same_files() {
    let serial = Sandbox::new();
    let parallel = Sandbox::new();
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/java");

    for entry in walkdir::WalkDir::new(&corpus)
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() && entry.path().extension().is_some_and(|ext| ext == "java")
        {
            let relative = entry
                .path()
                .strip_prefix(&corpus)
                .expect("inside the corpus");
            let text = fs::read_to_string(entry.path()).expect("fixtures are readable");

            for copy in 0..8 {
                let name = format!("copy{copy}/{}", relative.display());

                serial.write(&name, &text);
                parallel.write(&name, &text);
            }
        }
    }

    for sandbox in [&serial, &parallel] {
        sandbox.write("java-formatter.toml", SORT_ELEMENTS);

        for copy in 0..8 {
            sandbox
                .write(&format!("copy{copy}/src/lib/Column.java"), COLUMN)
                .write(&format!("copy{copy}/src/app/Entity.java"), ENTITY);
        }
    }

    serial.command().args(["--jobs", "1", "."]).assert().code(0);
    parallel
        .command()
        .args(["--jobs", "8", "."])
        .assert()
        .code(0);

    for entry in walkdir::WalkDir::new(serial.dir.path())
        .into_iter()
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() {
            let relative = entry
                .path()
                .strip_prefix(serial.dir.path())
                .expect("inside the sandbox");
            let other =
                fs::read_to_string(parallel.dir.path().join(relative)).expect("the same tree");

            assert_eq!(
                fs::read_to_string(entry.path()).expect("readable"),
                other,
                "{}",
                relative.display()
            );
        }
    }
}

#[test]
fn annotation_elements_follow_a_type_declared_elsewhere_in_the_source_root() {
    let sandbox = Sandbox::new();

    sandbox
        .write("java-formatter.toml", SORT_ELEMENTS)
        .write("src/main/java/lib/Column.java", COLUMN)
        .write("src/main/java/app/Entity.java", ENTITY);

    sandbox
        .command()
        .arg("src/main/java/app/Entity.java")
        .assert()
        .code(0);

    assert_eq!(sandbox.read("src/main/java/app/Entity.java"), SORTED_ENTITY);
}

#[test]
fn stdin_resolves_annotation_types_around_its_filepath() {
    let sandbox = Sandbox::new();

    sandbox
        .write("java-formatter.toml", SORT_ELEMENTS)
        .write("src/main/java/lib/Column.java", COLUMN);

    sandbox
        .command()
        .args([
            "--stdin",
            "--stdin-filepath",
            "src/main/java/app/Entity.java",
        ])
        .write_stdin(ENTITY)
        .assert()
        .code(0)
        .stdout(SORTED_ENTITY);
}

#[test]
fn annotation_elements_stay_put_without_the_setting_or_the_type() {
    let sandbox = Sandbox::new();

    sandbox
        .write("off/src/lib/Column.java", COLUMN)
        .write("off/src/app/Entity.java", ENTITY)
        .write("missing/java-formatter.toml", SORT_ELEMENTS)
        .write("missing/src/app/Entity.java", ENTITY);

    sandbox.command().args(["off", "missing"]).assert().code(0);

    assert_eq!(sandbox.read("off/src/app/Entity.java"), ENTITY);
    assert_eq!(sandbox.read("missing/src/app/Entity.java"), ENTITY);
}

#[test]
fn allow_errors_formats_around_broken_code() {
    let sandbox = Sandbox::new();
    let broken = "class A {\n  int bad = ;\n  void run() { int x=1; foo(x + ; }\n}\n";

    sandbox.write("A.java", broken);
    sandbox.command().arg("A.java").assert().code(2);

    assert_eq!(sandbox.read("A.java"), broken);

    sandbox
        .command()
        .args(["--allow-errors", "A.java"])
        .assert()
        .code(0);

    assert_eq!(
        sandbox.read("A.java"),
        "class A {\n\n    int bad = ;\n    void run() {\n        int x = 1;\n        foo(x + ;\n    }\n}\n"
    );
}

#[test]
fn dependency_annotations_come_from_the_local_maven_repository() {
    let sandbox = Sandbox::new();
    let entity = "package app;\n\nimport org.lib.Column;\n\nclass Entity {\n\n    @Column(length = 3, name = \"n\")\n    int f;\n}\n";

    sandbox
        .write(
            "home/.m2/repository/org/lib/lib/1.0/lib-1.0.pom",
            "<project><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1.0</version></project>",
        )
        .write(
            "pom.xml",
            "<project><groupId>app</groupId><artifactId>app</artifactId><version>1</version><dependencies><dependency><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1.0</version></dependency></dependencies></project>",
        )
        .write("java-formatter.toml", SORT_ELEMENTS)
        .write("src/main/java/app/Entity.java", entity);
    classes::write_jar(
        &sandbox.path("home/.m2/repository/org/lib/lib/1.0/lib-1.0.jar"),
        &[(
            "org/lib/Column.class",
            classes::annotation_class("org/lib/Column", &["name", "length"]),
        )],
    );

    sandbox.command().arg("src").assert().code(0);

    assert_eq!(sandbox.read("src/main/java/app/Entity.java"), entity);

    sandbox
        .command()
        .args(["--set", "java.dependency-annotations=true", "src"])
        .assert()
        .code(0);

    assert_eq!(
        sandbox.read("src/main/java/app/Entity.java"),
        entity.replace("length = 3, name = \"n\"", "name = \"n\", length = 3")
    );
}

const PUBLIC_CLASS: u16 = 0x0021;
const PACKAGE_CLASS: u16 = 0x0020;
const PUBLIC_STATIC: u16 = 0x0009;
const PUBLIC_INNER: u16 = 0x0001;
const PUBLIC_STATIC_INTERFACE: u16 = 0x0609;
const OBJECT: &str = "java/lang/Object";
const JDK_CLASSES: [(&str, &[&str]); 3] = [
    (
        "java/lang",
        &[
            "Deprecated",
            "Exception",
            "Integer",
            "Math",
            "Object",
            "Override",
            "String",
            "System",
        ],
    ),
    (
        "java/util",
        &[
            "ArrayList",
            "Collections",
            "Date",
            "HashMap",
            "HashSet",
            "List",
            "Map",
            "Objects",
            "Optional",
            "Set",
            "Timer",
        ],
    ),
    ("java/io", &["File", "IOException", "InputStream", "Reader"]),
];
const LIB_POM: &str = "<project><groupId>org.lib</groupId><artifactId>lib</artifactId><version>1.0</version></project>";

fn fake_jdk(sandbox: &Sandbox) -> std::path::PathBuf {
    let entries: Vec<(String, Vec<u8>)> = JDK_CLASSES
        .iter()
        .flat_map(|(package, classes)| {
            classes.iter().map(move |class| {
                (
                    format!("LMNOPQR/java.base/{package}/{class}.sig"),
                    classes::class_with_members(
                        &format!("{package}/{class}"),
                        PUBLIC_CLASS,
                        OBJECT,
                        &[],
                    ),
                )
            })
        })
        .collect();
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.clone()))
        .collect();

    sandbox.write("jdk/release", "JAVA_VERSION=\"25.0.1\"\n");
    classes::write_jar(&sandbox.path("jdk/lib/ct.sym"), &borrowed);
    sandbox.path("jdk")
}

fn wildcard_project(sandbox: &Sandbox, with_jar: bool) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wildcards/project");

    for entry in walkdir::WalkDir::new(&fixture) {
        let entry = entry.expect("the fixture tree is readable");

        if entry.file_type().is_file() {
            let relative = entry
                .path()
                .strip_prefix(&fixture)
                .expect("inside the fixture");
            let text = fs::read_to_string(entry.path()).expect("fixtures are UTF-8");

            sandbox.write(&relative.to_string_lossy(), &text);
        }
    }

    sandbox.write("home/.m2/repository/org/lib/lib/1.0/lib-1.0.pom", LIB_POM);

    if with_jar {
        classes::write_jar(
            &sandbox.path("home/.m2/repository/org/lib/lib/1.0/lib-1.0.jar"),
            &[
                (
                    "org/lib/Widget.class",
                    classes::plain_class("org/lib/Widget", PUBLIC_CLASS),
                ),
                (
                    "org/lib/Gadget.class",
                    classes::plain_class("org/lib/Gadget", PUBLIC_CLASS),
                ),
                (
                    "org/lib/Date.class",
                    classes::plain_class("org/lib/Date", PUBLIC_CLASS),
                ),
                (
                    "org/lib/Internal.class",
                    classes::plain_class("org/lib/Internal", PACKAGE_CLASS),
                ),
                (
                    "org/lib/Assertions.class",
                    classes::class_with_members("org/lib/Assertions", PUBLIC_CLASS, OBJECT, &[]),
                ),
                (
                    "org/lib/BaseMatchers.class",
                    classes::class_with_members(
                        "org/lib/BaseMatchers",
                        PUBLIC_CLASS,
                        OBJECT,
                        &[("Description", PUBLIC_STATIC_INTERFACE)],
                    ),
                ),
                (
                    "org/lib/Matchers.class",
                    classes::class_with_members(
                        "org/lib/Matchers",
                        PUBLIC_CLASS,
                        "org/lib/BaseMatchers",
                        &[("Matcher", PUBLIC_STATIC), ("Set", PUBLIC_INNER)],
                    ),
                ),
                (
                    "org/lib/Broken.class",
                    classes::class_with_members(
                        "org/lib/Broken",
                        PUBLIC_CLASS,
                        "org/gone/Missing",
                        &[],
                    ),
                ),
            ],
        );
    }
}

fn java_files(root: &Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<std::path::PathBuf> = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "java"))
        .map(|entry| {
            entry
                .path()
                .strip_prefix(root)
                .expect("inside the root")
                .to_path_buf()
        })
        .collect();

    files.sort();
    files
}

#[test]
fn wildcard_imports_expand_and_collapse_against_the_jdk_the_jars_and_the_tree() {
    let expected_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/expected/wildcards");
    let updating = std::env::var_os("UPDATE_EXPECT").is_some_and(|value| value == "1");
    let mut failures = Vec::new();

    for mode in ["expand", "collapse"] {
        let sandbox = Sandbox::new();
        let setting = format!("java.wildcard-imports={mode}");

        wildcard_project(&sandbox, true);

        let jdk = fake_jdk(&sandbox);

        sandbox
            .command()
            .env("JAVA_HOME", &jdk)
            .args(["--set", &setting, "src"])
            .assert()
            .code(0);
        sandbox
            .command()
            .env("JAVA_HOME", &jdk)
            .args(["--check", "--set", &setting, "src"])
            .assert()
            .code(0);

        for relative in java_files(&sandbox.path("src")) {
            let actual = sandbox.read(&format!("src/{}", relative.display()));
            let expected_path = expected_root.join(mode).join("src").join(&relative);

            if updating {
                fs::create_dir_all(expected_path.parent().expect("files have parents"))
                    .expect("the expected tree is writable");
                fs::write(&expected_path, &actual).expect("the expected tree is writable");
            }

            if fs::read_to_string(&expected_path).ok().as_deref() != Some(actual.as_str()) {
                failures.push(format!("{mode}: {}\n{actual}", relative.display()));
            }
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn wildcard_imports_stay_without_a_jdk_or_with_a_missing_jar() {
    for (with_jar, with_jdk) in [(false, true), (true, false)] {
        let sandbox = Sandbox::new();

        wildcard_project(&sandbox, with_jar);

        let jdk = fake_jdk(&sandbox);

        sandbox.command().arg("src").assert().code(0);

        let mut command = sandbox.command();

        if with_jdk {
            command.env("JAVA_HOME", &jdk);
        }

        command
            .args(["--check", "--set", "java.wildcard-imports=expand", "src"])
            .assert()
            .code(0);
    }
}

#[test]
fn stdin_expands_wildcards_around_its_filepath() {
    let sandbox = Sandbox::new();

    wildcard_project(&sandbox, true);

    let jdk = fake_jdk(&sandbox);
    let source = sandbox.read("src/test/java/app/ExpandingTest.java");

    sandbox
        .command()
        .env("JAVA_HOME", &jdk)
        .args([
            "--set",
            "java.wildcard-imports=expand",
            "--stdin",
            "--stdin-filepath",
            "src/test/java/app/ExpandingTest.java",
        ])
        .write_stdin(source.clone())
        .assert()
        .code(0)
        .stdout(source.replace("java.util.*", "java.util.List"));
}

#[test]
fn the_element_table_can_be_set_inline() {
    let sandbox = Sandbox::new();

    sandbox.write("java-formatter.toml", SORT_ELEMENTS).write(
        "A.java",
        "class A {\n\n    @x.Y(b = 1, a = 2)\n    int f;\n}\n",
    );

    sandbox
        .command()
        .args([
            "--set",
            "java.annotation-elements={ \"x.Y\" = [\"a\", \"b\"] }",
            "A.java",
        ])
        .assert()
        .code(0);

    assert_eq!(
        sandbox.read("A.java"),
        "class A {\n\n    @x.Y(a = 2, b = 1)\n    int f;\n}\n"
    );

    sandbox
        .command()
        .args([
            "--set",
            "java.annotation-elements={ \"x.Y\" = [\"a\", \"a\"] }",
            "A.java",
        ])
        .assert()
        .code(2);
}

#[test]
fn completions_cover_every_shell_and_flag() {
    let scripts = [
        ("bash", "complete -F _java__formatter"),
        ("fish", "complete -c java-formatter"),
        ("zsh", "#compdef java-formatter"),
        ("elvish", "edit:completion:arg-completer[java-formatter]"),
        ("powershell", "Register-ArgumentCompleter"),
    ];

    for (shell, marker) in scripts {
        Command::cargo_bin("java-formatter")
            .expect("the binary is built")
            .args(["--completions", shell])
            .assert()
            .code(0)
            .stdout(
                predicate::str::contains(marker).and(predicate::str::contains("stdin-filepath")),
            );
    }
}

#[test]
fn completions_refuse_other_arguments() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", UNFORMATTED);

    sandbox
        .command()
        .args(["--completions", "fish", "A.java"])
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty());

    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
}

fn tracked_pair(sandbox: &Sandbox) {
    sandbox
        .write("A.java", UNFORMATTED)
        .write("B.java", UNFORMATTED)
        .repository()
        .commit_all("initial");
}

#[test]
fn changed_formats_modified_tracked_files_only() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.write("A.java", "class A {\n  void other() { int y=2; }\n}\n");

    sandbox
        .git_command()
        .arg("--changed")
        .assert()
        .code(0)
        .stdout(predicate::str::contains("A.java").and(predicate::str::contains("B.java").not()));

    assert_eq!(
        sandbox.read("A.java"),
        "class A {\n\n    void other() {\n        int y = 2;\n    }\n}\n"
    );
    assert_eq!(sandbox.read("B.java"), UNFORMATTED);
}

#[test]
fn changed_includes_staged_files() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox
        .write("B.java", "class B {\n  int x=1;\n}\n")
        .git(&["add", "B.java"]);

    sandbox
        .git_command()
        .args(["--changed", "--check"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("B.java").and(predicate::str::contains("A.java").not()));

    assert_eq!(sandbox.read("B.java"), "class B {\n  int x=1;\n}\n");
}

#[test]
fn changed_includes_untracked_files_but_not_ignored_ones() {
    let sandbox = Sandbox::new();

    sandbox
        .write(".gitignore", "generated/\n")
        .write("A.java", UNFORMATTED)
        .repository()
        .commit_all("initial");
    sandbox
        .write("New.java", UNFORMATTED)
        .write("generated/Gen.java", UNFORMATTED);

    sandbox.git_command().arg("--changed").assert().code(0);

    assert_eq!(sandbox.read("New.java"), FORMATTED);
    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
    assert_eq!(sandbox.read("generated/Gen.java"), UNFORMATTED);

    sandbox
        .git_command()
        .args(["--changed", "generated/Gen.java"])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("generated/Gen.java"), UNFORMATTED);
}

#[test]
fn changed_skips_deleted_files() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    fs::remove_file(sandbox.path("A.java")).expect("the file exists");

    sandbox
        .git_command()
        .args(["--changed", "--check"])
        .assert()
        .code(0)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());

    assert_eq!(sandbox.read("B.java"), UNFORMATTED);
}

#[test]
fn changed_with_nothing_changed_formats_nothing() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);

    sandbox
        .git_command()
        .arg("--changed")
        .assert()
        .code(0)
        .stdout(predicate::str::is_empty());

    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
    assert_eq!(sandbox.read("B.java"), UNFORMATTED);
}

#[test]
fn changed_works_from_a_subdirectory_and_with_named_paths() {
    let sandbox = Sandbox::new();

    sandbox
        .write("app/A.java", UNFORMATTED)
        .write("lib/B.java", UNFORMATTED)
        .repository()
        .commit_all("initial");
    sandbox
        .write("app/A.java", "class A {\n  int x=1;\n}\n")
        .write("lib/B.java", "class B {\n  int y=1;\n}\n");

    sandbox
        .git_command()
        .current_dir(sandbox.path("app"))
        .arg("--changed")
        .assert()
        .code(0);

    assert_eq!(
        sandbox.read("app/A.java"),
        "class A {\n\n    int x = 1;\n}\n"
    );
    assert_eq!(sandbox.read("lib/B.java"), "class B {\n  int y=1;\n}\n");

    sandbox
        .git_command()
        .args(["--changed", "app"])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("lib/B.java"), "class B {\n  int y=1;\n}\n");
}

#[test]
fn since_covers_commits_after_the_merge_base_and_uncommitted_work() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.git(&["branch", "base"]);
    sandbox
        .write("A.java", "class A {\n  int a=1;\n}\n")
        .commit_all("change A");
    sandbox.write("C.java", UNFORMATTED).commit_all("add C");
    sandbox.write("D.java", UNFORMATTED);

    sandbox
        .git_command()
        .args(["--since", "base", "--check", "--message-format", "json"])
        .assert()
        .code(1)
        .stdout(
            predicate::str::contains("A.java")
                .and(predicate::str::contains("C.java"))
                .and(predicate::str::contains("D.java"))
                .and(predicate::str::contains("B.java").not()),
        );

    sandbox
        .git_command()
        .args(["--since", "base"])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("A.java"), "class A {\n\n    int a = 1;\n}\n");
    assert_eq!(sandbox.read("C.java"), FORMATTED);
    assert_eq!(sandbox.read("D.java"), FORMATTED);
    assert_eq!(sandbox.read("B.java"), UNFORMATTED);
}

#[test]
fn since_compares_against_the_merge_base_not_the_tip_of_the_revision() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.git(&["checkout", "-b", "feature"]);
    sandbox
        .write("Feature.java", UNFORMATTED)
        .commit_all("feature work");
    sandbox.git(&["checkout", "main"]);
    sandbox
        .write("Trunk.java", UNFORMATTED)
        .commit_all("trunk work");
    sandbox.git(&["checkout", "feature"]);

    sandbox
        .git_command()
        .args(["--since", "main"])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("Feature.java"), FORMATTED);
    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
    assert!(!sandbox.path("Trunk.java").exists());
}

#[test]
fn since_works_with_diff() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.git(&["branch", "base"]);
    sandbox.write("C.java", UNFORMATTED);

    sandbox
        .git_command()
        .args(["--since", "base", "--diff"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("C.java").and(predicate::str::contains("B.java").not()));

    assert_eq!(sandbox.read("C.java"), UNFORMATTED);
}

#[test]
fn changed_outside_a_repository_is_an_error_and_touches_nothing() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", UNFORMATTED);

    let parent = sandbox
        .path("")
        .parent()
        .expect("the sandbox has a parent")
        .to_path_buf();

    sandbox
        .git_command()
        .env("GIT_CEILING_DIRECTORIES", parent)
        .args(["--changed", "--message-format", "json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("not-a-git-repository"));

    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
}

#[test]
fn an_unknown_revision_is_an_error_and_touches_nothing() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.write("C.java", UNFORMATTED);

    sandbox
        .git_command()
        .args(["--since", "no-such-branch", "--message-format", "json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("git-revision-unknown"));

    sandbox
        .git_command()
        .args(["--since=--output=x", "--message-format", "json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("git-revision-unknown"));

    assert_eq!(sandbox.read("C.java"), UNFORMATTED);
}

#[test]
fn a_repository_without_commits_has_no_head_to_compare_against() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", UNFORMATTED).repository();

    sandbox
        .git_command()
        .args(["--changed", "--message-format", "json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("git-revision-unknown"));

    assert_eq!(sandbox.read("A.java"), UNFORMATTED);
}

#[test]
fn unrelated_histories_have_no_merge_base() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.git(&["checkout", "--orphan", "other"]);
    sandbox
        .write("Other.java", UNFORMATTED)
        .commit_all("orphan");
    sandbox.git(&["checkout", "main"]);

    sandbox
        .git_command()
        .args(["--since", "other", "--message-format", "json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("git-no-merge-base"));
}

#[test]
fn a_missing_git_binary_is_an_error_and_touches_nothing() {
    let sandbox = Sandbox::new();

    tracked_pair(&sandbox);
    sandbox.write("C.java", UNFORMATTED);

    sandbox
        .git_command()
        .env("PATH", sandbox.path("no-such-bin"))
        .args(["--changed", "--message-format", "json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("git-unavailable"));

    assert_eq!(sandbox.read("C.java"), UNFORMATTED);
}

#[test]
fn changed_and_since_conflict_with_each_other_and_with_stdin() {
    let sandbox = Sandbox::new();

    for arguments in [
        vec!["--changed", "--since", "main"],
        vec!["--changed", "--stdin"],
        vec!["--since", "main", "--stdin"],
    ] {
        sandbox
            .command()
            .args(arguments)
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty());
    }
}

#[test]
fn import_style_prints_the_config_and_lists_what_it_skipped() {
    let sandbox = Sandbox::new();

    sandbox.write(
        "style.xml",
        "<code_scheme name=\"Team\" version=\"173\">\n<option name=\"RIGHT_MARGIN\" value=\"100\" />\n<option name=\"WRAP_COMMENTS\" value=\"true\" />\n</code_scheme>\n",
    );

    Command::cargo_bin("java-formatter")
        .expect("the binary is built")
        .current_dir(sandbox.dir.path())
        .env_clear()
        .args(["--import-style", "style.xml"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("max-width = 100\n"))
        .stderr("skipped WRAP_COMMENTS = \"true\": java-formatter has no matching setting\n");
}

#[test]
fn import_style_refuses_other_arguments_and_foreign_files() {
    let sandbox = Sandbox::new();

    sandbox.write(
        "pom.xml",
        "<project><modelVersion>4.0.0</modelVersion></project>\n",
    );

    for args in [
        &["--import-style", "pom.xml", "--check"][..],
        &["--import-style", "pom.xml"][..],
    ] {
        Command::cargo_bin("java-formatter")
            .expect("the binary is built")
            .current_dir(sandbox.dir.path())
            .env_clear()
            .args(args)
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty());
    }

    Command::cargo_bin("java-formatter")
        .expect("the binary is built")
        .current_dir(sandbox.dir.path())
        .env_clear()
        .args(["--import-style", "pom.xml"])
        .assert()
        .stderr(predicate::str::contains(
            "neither an IntelliJ code style nor an Eclipse formatter profile",
        ));

    assert_eq!(
        sandbox.read("pom.xml"),
        "<project><modelVersion>4.0.0</modelVersion></project>\n"
    );
}

const METHODS: &str = "class A {\n  void one() {\n    int a=1;\n    int b=2;\n    int c=3;\n  }\n\n  void two() {\n    int d=4;\n  }\n}\n";

fn methods_with(line: usize, replacement: &str) -> String {
    METHODS
        .lines()
        .enumerate()
        .map(|(index, text)| {
            if index + 1 == line {
                format!("{replacement}\n")
            } else {
                format!("{text}\n")
            }
        })
        .collect()
}

#[test]
fn lines_formats_only_the_touched_statement_from_stdin() {
    let sandbox = Sandbox::new();

    sandbox
        .command()
        .args(["--stdin", "--lines", "4:4"])
        .write_stdin(METHODS)
        .assert()
        .code(0)
        .stdout(methods_with(4, "        int b = 2;"));
}

#[test]
fn lines_takes_several_ranges_for_one_named_file() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", METHODS);

    sandbox
        .command()
        .args(["--lines", "3:3", "--lines", "9:9", "A.java"])
        .assert()
        .code(0)
        .stdout(predicate::str::contains("Reformatted: A.java"));

    assert_eq!(
        sandbox.read("A.java"),
        METHODS
            .replace("    int a=1;", "        int a = 1;")
            .replace("    int d=4;", "        int d = 4;")
    );
}

#[test]
fn lines_works_with_check_and_diff() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", METHODS);

    sandbox
        .command()
        .args(["--check", "--lines", "7:7", "A.java"])
        .assert()
        .code(0)
        .stdout(predicate::str::is_empty());
    sandbox
        .command()
        .args(["--check", "--lines", "5:5", "A.java"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("Would reformat: A.java"));
    sandbox
        .command()
        .args(["--diff", "--lines", "5:5", "A.java"])
        .assert()
        .code(1)
        .stdout(
            predicate::str::contains("-    int c=3;")
                .and(predicate::str::contains("+        int c = 3;"))
                .and(predicate::str::contains("int b=2;\n").count(1))
                .and(predicate::str::contains("-    int b=2;").not()),
        );
    sandbox
        .command()
        .args(["--stdin", "--check", "--lines", "5:5"])
        .write_stdin(METHODS)
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty());

    assert_eq!(sandbox.read("A.java"), METHODS);
}

#[test]
fn lines_needs_stdin_or_exactly_one_file() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", METHODS).write("B.java", METHODS);

    for arguments in [
        vec!["--lines", "1:2"],
        vec!["--lines", "1:2", "."],
        vec!["--lines", "1:2", "A.java", "B.java"],
    ] {
        sandbox
            .command()
            .args(["--message-format", "json"])
            .args(arguments)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("lines-need-one-file"));
    }

    assert_eq!(sandbox.read("A.java"), METHODS);
    assert_eq!(sandbox.read("B.java"), METHODS);
}

#[test]
fn malformed_line_ranges_are_usage_errors() {
    let sandbox = Sandbox::new();

    sandbox.write("A.java", METHODS);

    for (value, message) in [
        ("4", "expected START:END"),
        ("0:3", "line numbers start at 1"),
        ("4:2", "ends at line 2, before it starts at line 4"),
        ("a:3", "`a` is not a line number"),
    ] {
        sandbox
            .command()
            .args(["--lines", value, "A.java"])
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty())
            .stderr(
                predicate::str::contains("invalid value").and(predicate::str::contains(message)),
            );
    }

    assert_eq!(sandbox.read("A.java"), METHODS);
}

#[test]
fn line_selections_conflict_with_each_other_and_git_diff_with_stdin() {
    let sandbox = Sandbox::new();

    for arguments in [
        vec!["--lines", "1:1", "--changed", "A.java"],
        vec!["--lines", "1:1", "--since", "main", "A.java"],
        vec!["--lines", "1:1", "--git-diff", "A.java"],
        vec!["--git-diff", "--stdin"],
    ] {
        sandbox
            .command()
            .args(arguments)
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty());
    }
}

#[test]
fn lines_on_a_build_file_formats_all_of_it_or_nothing() {
    let sandbox = Sandbox::new();
    let script = "plugins {\n`java-library`\n}\n";

    sandbox.write("build.gradle.kts", script);

    sandbox
        .command()
        .args(["--lines", "10:20", "build.gradle.kts"])
        .assert()
        .code(0);

    assert_eq!(sandbox.read("build.gradle.kts"), script);

    sandbox
        .command()
        .args(["--lines", "3:3", "build.gradle.kts"])
        .assert()
        .code(0);

    assert_eq!(
        sandbox.read("build.gradle.kts"),
        "plugins {\n    `java-library`\n}\n"
    );
}

fn tracked_methods(sandbox: &Sandbox) {
    sandbox
        .write("A.java", METHODS)
        .write("B.java", METHODS)
        .repository()
        .commit_all("initial");
}

#[test]
fn git_diff_formats_only_the_changed_lines() {
    let sandbox = Sandbox::new();

    tracked_methods(&sandbox);
    sandbox.write("A.java", &methods_with(4, "    int b=22;"));

    sandbox
        .git_command()
        .arg("--git-diff")
        .assert()
        .code(0)
        .stdout(predicate::str::contains("A.java").and(predicate::str::contains("B.java").not()));

    assert_eq!(
        sandbox.read("A.java"),
        methods_with(4, "        int b = 22;")
    );
    assert_eq!(sandbox.read("B.java"), METHODS);
}

#[test]
fn git_diff_formats_untracked_and_added_files_whole() {
    let sandbox = Sandbox::new();

    tracked_methods(&sandbox);
    sandbox
        .write("New.java", UNFORMATTED)
        .write("Staged.java", UNFORMATTED)
        .git(&["add", "Staged.java"]);

    sandbox.git_command().arg("--git-diff").assert().code(0);

    assert_eq!(sandbox.read("New.java"), FORMATTED);
    assert_eq!(sandbox.read("Staged.java"), FORMATTED);
    assert_eq!(sandbox.read("A.java"), METHODS);
}

#[test]
fn git_diff_formats_the_neighbours_of_a_deletion() {
    let sandbox = Sandbox::new();

    tracked_methods(&sandbox);
    sandbox.write("A.java", &METHODS.replace("    int b=2;\n", ""));

    sandbox.git_command().arg("--git-diff").assert().code(0);

    assert_eq!(
        sandbox.read("A.java"),
        "class A {\n  void one() {\n        int a = 1;\n        int c = 3;\n  }\n\n  void two() {\n    int d=4;\n  }\n}\n"
    );
}

#[test]
fn git_diff_leaves_a_file_whose_changes_touch_no_item() {
    let sandbox = Sandbox::new();

    tracked_methods(&sandbox);
    sandbox.write(
        "A.java",
        &METHODS.replace("  }\n\n  void two", "  }\n\n\n  void two"),
    );

    sandbox
        .git_command()
        .args(["--git-diff", "--check"])
        .assert()
        .code(0)
        .stdout(predicate::str::is_empty());
}

#[test]
fn git_diff_with_since_reads_hunks_from_the_merge_base() {
    let sandbox = Sandbox::new();

    tracked_methods(&sandbox);
    sandbox.git(&["checkout", "-b", "feature"]);
    sandbox
        .write("A.java", &methods_with(3, "    int a=11;"))
        .commit_all("feature work");
    sandbox.write("B.java", &methods_with(9, "    int d=44;"));

    sandbox
        .git_command()
        .args(["--git-diff", "--since", "main", "--diff"])
        .assert()
        .code(1)
        .stdout(
            predicate::str::contains("+        int a = 11;")
                .and(predicate::str::contains("+        int d = 44;"))
                .and(predicate::str::contains("-    int b").not()),
        );

    sandbox
        .git_command()
        .args(["--git-diff", "--since", "main"])
        .assert()
        .code(0);

    assert_eq!(
        sandbox.read("A.java"),
        methods_with(3, "        int a = 11;")
    );
    assert_eq!(
        sandbox.read("B.java"),
        methods_with(9, "        int d = 44;")
    );
}

#[test]
fn git_diff_formats_a_changed_build_file_whole() {
    let sandbox = Sandbox::new();

    sandbox
        .write("build.gradle.kts", "plugins {\n`java-library`\n}\n")
        .repository()
        .commit_all("initial");
    sandbox.write(
        "build.gradle.kts",
        "plugins {\n`java-library`\n}\n\nversion=\"1\"\n",
    );

    sandbox.git_command().arg("--git-diff").assert().code(0);

    assert!(
        sandbox
            .read("build.gradle.kts")
            .starts_with("plugins {\n    `java-library`\n}\n")
    );
}

#[test]
fn git_diff_reads_paths_that_git_quotes() {
    let sandbox = Sandbox::new();
    let name = "caf\u{e9} \"x\".java";

    sandbox
        .write(name, METHODS)
        .repository()
        .commit_all("initial");
    sandbox.write(name, &methods_with(4, "    int b=22;"));

    sandbox.git_command().arg("--git-diff").assert().code(0);

    assert_eq!(sandbox.read(name), methods_with(4, "        int b = 22;"));
}
