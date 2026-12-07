#[path = "support/packages.rs"]
mod packages;
#[path = "support/profiles.rs"]
mod profiles;

use std::{
    fs,
    path::{Path, PathBuf},
};

use java_formatter::{
    Context, Error, Style,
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
        let (name, style) = &styles[usize::from(selector) % styles.len()];
        let (wildcards, settings) = WILDCARD_STYLES[usize::from(selector) % WILDCARD_STYLES.len()];

        let wildcard_style =
            Style::with_settings(wildcards, settings.iter().copied()).expect("valid settings");
        let universe = packages::universe(&[source]);
        let origin = path.display().to_string();

        check_stable(name, style, source, &origin);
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
