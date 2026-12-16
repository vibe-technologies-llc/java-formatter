use std::{fmt::Write, fs, hint::black_box, path::Path};

use clap::Parser;
use criterion::{Criterion, criterion_group, criterion_main};
use java_formatter::{Style, cli::Cli, java, runner};

const METHODS: usize = 400;
const TREE_COPIES: usize = 40;

fn large_source() -> String {
    let mut source = String::from(
        "package bench;\n\nimport java.util.*;\nimport java.util.stream.*;\n\npublic class Large {\n",
    );

    for index in 0..METHODS {
        let _ = write!(
            source,
            "    // Method number {index}.\n    public List<String> method{index}(List<String> input, int limit) {{\n        int a = {index}; int b = limit * 2; int total = a + b;\n        if (total > 10 && input.size() < limit || input.isEmpty()) {{ return input.stream().filter(value -> value.length() > 3).map(String::toUpperCase).sorted().collect(Collectors.toList()); }}\n        for (int i = 0; i < total; i++) {{ input.add(String.valueOf(i)); }}\n        return switch (a % 3) {{ case 0 -> input; case 1 -> {{ yield List.of(\"one\", \"two\", \"three\"); }} default -> new ArrayList<>(input); }};\n    }}\n\n"
        );
    }

    source.push_str("}\n");
    source
}

fn single_file(c: &mut Criterion) {
    let source = large_source();
    let style = Style::default();
    let path = Path::new("Large.java");

    c.bench_function("format a 400-method file", |b| {
        b.iter(|| {
            java::format(black_box(&source), &style, path).expect("the bench source formats")
        });
    });
}

fn tree(c: &mut Criterion) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/java");
    let sources: Vec<(String, String)> = walkdir::WalkDir::new(&fixtures)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "java"))
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (
                name,
                fs::read_to_string(entry.path()).expect("fixtures are readable"),
            )
        })
        .collect();
    let large = large_source();

    for copy in 0..TREE_COPIES {
        let copy_dir = dir.path().join(format!("copy{copy}"));

        fs::create_dir_all(&copy_dir).expect("the tree is writable");

        for (name, text) in &sources {
            fs::write(copy_dir.join(name), text).expect("the tree is writable");
        }

        fs::write(copy_dir.join("Large.java"), &large).expect("the tree is writable");
    }

    let root = dir.path().to_string_lossy().into_owned();
    let mut group = c.benchmark_group("check a tree");

    group.sample_size(10);

    for jobs in ["1", "0"] {
        let cli = Cli::parse_from([
            "java-formatter",
            "--check",
            "--quiet",
            "--no-config",
            "--jobs",
            jobs,
            &root,
        ]);
        let label = if jobs == "1" {
            "one thread"
        } else {
            "all cores"
        };

        group.bench_function(label, |b| b.iter(|| runner::run(&cli)));
    }

    group.finish();
}

criterion_group!(benches, single_file, tree);
criterion_main!(benches);
