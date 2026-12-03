#[path = "support/fixtures.rs"]
mod fixtures;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use java_formatter::{FileKind, config::AnnotationOrder, format_file};
use walkdir::WalkDir;

use crate::fixtures::{fixtures, style_for};

fn compile(source: &Path, out: &Path) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|error| error.to_string())?;

    let output = Command::new("javac")
        .args([
            "-g:none",
            "-proc:none",
            "-implicit:none",
            "-nowarn",
            "-XDsuppressNotes",
            "-d",
        ])
        .arg(out)
        .arg(source)
        .output()
        .map_err(|error| format!("javac could not start: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn class_files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<(PathBuf, Vec<u8>)> = WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            let relative = entry
                .path()
                .strip_prefix(dir)
                .expect("inside the output dir")
                .to_path_buf();
            let bytes = fs::read(entry.path()).expect("class files are readable");
            (relative, bytes)
        })
        .collect();

    files.sort();
    files
}

#[test]
#[ignore = "needs javac on PATH; run with --run-ignored"]
fn formatted_java_fixtures_compile_to_the_same_class_files() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let mut failures = Vec::new();

    for (index, fixture) in fixtures("java").into_iter().enumerate() {
        assert_eq!(FileKind::detect(&fixture), Some(FileKind::Java));

        let style = style_for(&fixture);
        let source = fs::read_to_string(&fixture).expect("fixtures are UTF-8");

        let formatted =
            format_file(FileKind::Java, &source, &style, &fixture).expect("fixtures format");

        let name = fixture.file_name().expect("fixtures have names");
        let case = scratch.path().join(index.to_string());
        let (before_src, after_src) = (case.join("before-src"), case.join("after-src"));

        fs::create_dir_all(&before_src).expect("scratch is writable");
        fs::create_dir_all(&after_src).expect("scratch is writable");
        fs::write(before_src.join(name), &source).expect("scratch is writable");
        fs::write(after_src.join(name), &formatted).expect("scratch is writable");

        let (before, after) = (case.join("before"), case.join("after"));

        if let Err(error) = compile(&before_src.join(name), &before) {
            failures.push(format!(
                "{}: the fixture itself does not compile:\n{error}",
                fixture.display()
            ));
            continue;
        }
        if let Err(error) = compile(&after_src.join(name), &after) {
            failures.push(format!(
                "{}: the formatted output does not compile:\n{error}",
                fixture.display()
            ));
            continue;
        }

        let changes_class_files = style.java.adds_final()
            || style.java.sort_annotations != AnnotationOrder::Source
            || style.java.sort_annotation_elements;
        if !changes_class_files && class_files(&before) != class_files(&after) {
            failures.push(format!(
                "{}: formatting changed the compiled class files",
                fixture.display()
            ));
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}
