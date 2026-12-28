#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/packages.rs"]
mod packages;
#[path = "support/profiles.rs"]
mod profiles;

use std::{
    fs,
    path::{Path, PathBuf},
};

use java_formatter::{
    Context, Error, LineRange, LineSet, Style,
    java::{self, lexer::lex, packages::Packages},
};

const WILDCARD_STYLES: [(&str, &[(&str, &str)]); 2] = [
    ("expand", &[("java.wildcard-imports", "expand")]),
    (
        "collapse",
        &[
            ("java.wildcard-imports", "collapse"),
            ("java.wildcard-threshold", "2"),
        ],
    ),
];

const CASES: &[&str] = &[
    "class A {\n    static // a\n    public // b\n    int x;\n}",
    "class A {\n    final // a\n    public int // b\n    x;\n}",
    "class A {\n    int y;\n\n    final /* a */ public int x;\n}",
    "final\n// a\npublic class A implements B {}",
    "class A {\n    @B final\n    // a\n    public int x;\n}",
    "interface A {\n    public /* a */\n    int x = 1;\n}",
    "interface A {\n    final // a\n    static public int x = 1;\n}",
    "class A {\n    int[] x = {1,\n        2, /* a */\n    };\n}",
    "class A {\n    int[] x = {1, 2 /* a */\n        , /* b */\n    };\n}",
    "enum A {\n    B, C, /* a */\n    ;\n}",
    "class A { void f() { while (b) g() /*\n*/\n; } }",
    "class A { void f() { g()/* a */\n/*\n*/; } }",
    "{static public v l;}",
    "class A { void f() { static public class L {} } }",
    "{/**/\n/*\n*/}",
    "class A { void f() {/**/\n/*\nplain\n*/} }",
    "//\n\nimport p;/**/;",
    "class A {\n    //\n\n    /**/ int x;\n}\n",
    "/**/import s;\n//\n\nimport r;",
    "//\n\n/**/ import s;\n",
    "import s;/**/{}",
    "import s; /* a */ /* b */ class A {}",
    "module\nl{. 0;}",
    "module a { requires 1 .x; exports a. 0; }",
    "{\\u<<5;}",
    "class A { int \\u\u{e9}5; }",
    "class G {\npublic Object a(@Override @Ok /* c */ int a0) {\n}\n}\n",
    "class G {\npublic Object a(@Override @Ok /* c */\nint a0) {\n}\n}\n",
    "class G {\npublic Object a(@Ok /* c */\n@Override int a0) {\n}\n}\n",
    "class G {\npublic Object a(int value0, @Ok /* c */\n@Override int a1) {\n}\n}\n",
    "class A {\n    @Zzz\n    final @Override\n    public void f() {}\n}\n",
    "class A {\n    @Bbbb @Aa /* c */ @C int x;\n    void f(@Bb @A final @C int y) {}\n}\n",
    "//\nimport u;",
    "/**//**/",
    "//\n/**/",
    "import s;/**/",
    "{}\n//\n\nimport a;;",
    "class A {} /* a */ /* b */",
    "class A {}\n\n// a\n\n/* b */ /* c */",
    "class A {} /* one */ /* two */",
    "class A { void f() { x = o & g /*\n */\n; } }\n",
    "/*java-formatter:off*/\n\nimport u;",
    "// @formatter:off\nimport z.Gone;\n// @formatter:on\nimport a.B;\nclass X { B b; }\n",
    "// c\nimport a.B;\nclass X {}\n",
    "// c\n\nimport a.B;\nclass X {}\n",
    "\"\"\"\n\\é",
    "class A { String s = \"\\é\"; }\n",
    "//w\n\nimport a.b;;\n// w\n\nimport a.b;",
    "package p;\n\nimport a.Gone;\n\n// A comment\n\nimport a.Gone;\npackage q;\n",
    "package p;\n\n/*\n * header\n */\n\nimport z.Unused;\nimport a.Used;\nclass A { Used u; }\n",
    "class A { int[] a = {/* one */ /* two */ value}; }\n",
    "class A { void f() { for (int i = 0; i < 1; i++) int b = (int) 1; } }\n",
    "interface I {\n    final\n    // c\n    public int X = 1;\n}\n",
    "interface I {\n    static /* c */ public int X = 1;\n    /* d */ public void m();\n}\n",
    "interface I {\n    abstract public @Deprecated void m();\n    @A\n    abstract @B public void n();\n}\n",
    "final class A {\n    final\n    /* c */\n    public void m() {}\n    static\n    // d\n    final void n() {}\n}\n",
    "import s;/* java-formatter:off */ class A {}\n",
    "/** a */ class A {}",
    "class A {\n    /** x */ int y; /** z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z */\n}\n",
    "class A { void f() { g(/**\n * a b c d e f g h i j k l m n o p q r s t u v w x y z a b c d e f g h\n */ 1); } }",
    "/**\n * {@code\n */\nclass A {}",
    "/**\n * <ul>\n * @param x the x\n */ class A {}",
    "/** @ */ class A {}",
    "class A {\n    void f() {}\n    /**\n     * dangling one two three four five six seven eight nine ten eleven twelve\n     */\n}\n",
    "/**/ /** a */ class A {}",
    "class A {} /** trailing at the end of the file, long enough to need wrapping if it were reflowed */",
    "/**\n * a {@link B#c(int,\n * int) d} @e\n * <p>\n * @return\n * <p> x\n */\nclass A {}",
    "/**\n\u{b}*/n(g e,e e){}",
    "class A {\n    int[] a = {\n 1,\n 10000 + 8 * 60, 10000 + 7 * 60 // c\n};\n}\n",
    "enum E {\n    A, B(1) // c\n}\nenum F { A, B /* c */ }\n",
    "class A {/*\nx\n*//*\n*  */\n/*p\n*/}",
    "class A { void f() { g(a /* x\n */\n, /* m\n */ b); } }\n",
    "{}\u{b}//\n\n%=\n//mpt!a;;",
    "/**/import s;\n// @f___rt r;",
    "// header\n\nimport a.Gone;\n    broken here;\n",
    "class A {\n    void f() {\n        a();\n\n\r        b( );\n    }\n}\n",
    "package p;\n// header\n\nimport a.Gone;\n",
    "class A { void f() {0 .E;} }",
    "class A { void f() { 1 .toString(); 1 .f; 1 .d; 0x1 .f; 07 .e; 1L .x; 1. .x; 1.5 .x; 1e5 .x; 1f .x; 0b1 .x; } }",
    "class A { void f() { 0 /* c */ .E; 1 // c\n .toString().trim().length(); } }",
    "class A {\nObject a() {\nfor (var a : items) { return a.a(a.a(\"aa    a  aa a    aaaaa aa  \", value -> a, a -> value).value(a, value -> new ArrayList<>(1000)).a()); }\n}\n}\n",
    "class A {\nObject a() {\nfor (int a = 0; a < a; a++) /* a */\n;\n}\n}\n",
    "class A {\nObject a() {\nif (a instanceof String text && text.isEmpty()) /* a */\nbreak; else if (a) if (!(124)) { break; } else return !1_000.5e3;\n}\n}\n",
    "class A {\n    void a() {\n        consume(items.stream().map(item -> item.trim()).filter(item -> !item.isEmpty()).collect(Collectors.toList()), other);\n    }\n}\n",
    "class A {\n    Object f(Object s) {\n        final Object r = switch (s) {\n            case Integer i -> List.of(first(i), second(i, i, i, i), third(i, i, i, i, i, i), fourth(i, i, i, i, i, i, i, i));\n            default -> { yield null; }\n        };\n        return r;\n    }\n}\n",
    "class A {\n    void f() {\n        a.b(x -> c.d(e).f(y -> {\n            y.g();\n        }));\n        v.h(r -> {\n            r.i();\n        }, () -> {\n            j();\n        });\n    }\n}\n",
    "class A {\n    Object f() {\n        return c.values().stream()\n            .filter(k -> switch (k.m()) {\n                case ONLY -> true;\n                default -> false;\n            })\n            .toList();\n    }\n}\n",
];

fn styles() -> Vec<(&'static str, Style)> {
    profiles::PROFILES
        .iter()
        .map(|(name, settings)| {
            let style =
                Style::with_settings(name, settings.iter().copied()).expect("profiles are valid");
            (*name, style)
        })
        .collect()
}

fn inputs(target: &str) -> Vec<(PathBuf, Vec<u8>)> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/regressions")
        .join(target);
    let mut inputs: Vec<(PathBuf, Vec<u8>)> = fs::read_dir(&directory)
        .expect("the regression directory exists")
        .map(|entry| {
            let path = entry.expect("the regression directory is readable").path();
            let bytes = fs::read(&path).expect("regression inputs are readable");
            (path, bytes)
        })
        .collect();

    inputs.sort();
    inputs
}

fn check_stable(name: &str, style: &Style, source: &str, origin: &str) {
    check_stable_with(name, style, source, origin, None);
}

fn check_stable_with(
    name: &str,
    style: &Style,
    source: &str,
    origin: &str,
    packages: Option<&Packages>,
) {
    let path = Path::new("Regression.java");

    for allow_errors in [false, true] {
        let context = Context {
            allow_errors,
            packages,
            ..Context::default()
        };
        let mode = format!("profile {name}, allow-errors {allow_errors}, on {origin}");
        let once = match java::format_with(source, style, path, &context) {
            Ok(once) => once,
            Err(error @ Error::UnsafeFormat { .. }) => panic!("{mode}: {error}"),
            Err(_) => continue,
        };

        let twice = java::format_with(&once, style, path, &context)
            .unwrap_or_else(|error| panic!("{mode}: the output no longer formats: {error}"));

        assert_eq!(twice, once, "{mode}: not idempotent");
    }
}

fn line_sets(source: &str) -> Vec<LineSet> {
    let count = source.lines().count().max(1);
    let line = |start: usize, end: usize| {
        LineSet::new([LineRange::new(start, end).expect("lines count from 1")])
    };

    (1..=count)
        .map(|number| line(number, number))
        .chain([line(1, count)])
        .collect()
}

fn check_ranges(name: &str, style: &Style, source: &str, origin: &str) {
    let path = Path::new("Regression.java");
    let formatted = [false, true].into_iter().find_map(|allow_errors| {
        let context = Context {
            allow_errors,
            ..Context::default()
        };

        java::format_with(source, style, path, &context)
            .ok()
            .map(|whole| (context, whole))
    });
    let Some((whole_context, whole)) = formatted else {
        return;
    };
    let allow_errors = whole_context.allow_errors;

    for lines in line_sets(source) {
        let context = Context {
            lines: Some(&lines),
            ..whole_context
        };
        let mode = format!(
            "profile {name}, allow-errors {allow_errors}, lines {:?}, on {origin}",
            lines.ranges()
        );

        let partial = java::format_with(source, style, path, &context)
            .unwrap_or_else(|error| panic!("{mode}: {error}"));
        let after = java::format_with(&partial, style, path, &whole_context)
            .unwrap_or_else(|error| panic!("{mode}: the output no longer formats: {error}"));

        assert_eq!(after, whole, "{mode}: partial output\n{partial}");
    }
}

#[test]
fn ranges_then_the_whole_file_match_the_whole_file() {
    let fixture_sources: Vec<(PathBuf, String)> = fixtures::fixtures("java")
        .into_iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "java")
        })
        .map(|path| {
            let source = fs::read_to_string(&path).expect("fixtures are UTF-8");
            (path, source)
        })
        .collect();

    for (path, source) in &fixture_sources {
        let origin = path.display().to_string();

        check_ranges("sidecar", &fixtures::style_for(path), source, &origin);
    }

    for (name, style) in styles() {
        for case in CASES {
            check_ranges(name, &style, case, &format!("{case:?}"));
        }

        for (path, source) in &fixture_sources {
            check_ranges(name, &style, source, &path.display().to_string());
        }
    }
}

#[test]
fn fuzz_findings_format_by_ranges_like_the_whole_file() {
    let styles = styles();

    for (path, bytes) in inputs("java_format") {
        let Some((&selector, rest)) = bytes.split_first() else {
            continue;
        };
        let Ok(source) = std::str::from_utf8(rest) else {
            continue;
        };
        let (name, style) = &styles[usize::from(selector) % styles.len()];

        check_ranges(name, style, source, &path.display().to_string());
    }
}

#[test]
fn listed_cases_are_safe_and_idempotent_under_every_profile() {
    for (name, style) in styles() {
        for case in CASES {
            check_stable(name, &style, case, &format!("{case:?}"));
        }
    }
}

#[test]
fn fuzz_findings_for_java_format_stay_fixed() {
    let styles = styles();

    for (path, bytes) in inputs("java_format") {
        let Some((&selector, rest)) = bytes.split_first() else {
            continue;
        };
        let Ok(source) = std::str::from_utf8(rest) else {
            continue;
        };
        let (wildcards, settings) = WILDCARD_STYLES[usize::from(selector) % WILDCARD_STYLES.len()];

        let wildcard_style =
            Style::with_settings(wildcards, settings.iter().copied()).expect("valid settings");
        let universe = packages::universe(&[source]);
        let origin = path.display().to_string();

        for (name, style) in &styles {
            check_stable(name, style, source, &origin);
        }

        check_stable_with(wildcards, &wildcard_style, source, &origin, Some(&universe));
    }
}

#[test]
fn fuzz_findings_for_java_lossless_stay_fixed() {
    for (path, bytes) in inputs("java_lossless") {
        let Ok(source) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let lexed = lex(source);

        let rebuilt: String = lexed
            .tokens
            .iter()
            .enumerate()
            .flat_map(|(index, token)| {
                lexed
                    .leading_trivia(index)
                    .iter()
                    .map(|trivia| lexed.trivia_text(trivia))
                    .chain(source.get(token.start as usize..token.end as usize))
                    .collect::<Vec<_>>()
            })
            .collect();

        assert_eq!(rebuilt, source, "lexing lost bytes of {}", path.display());
    }
}
