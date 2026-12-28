# java-formatter

A Rust 2024 formatter for Java, Gradle scripts, `gradle.properties`, version catalogs and Maven POMs. Its sister project is `rust-formatter`. It is one package (lib plus the `java-formatter` bin), a workspace member `xtask` for development tasks, `fuzz/`, which is its own workspace, `gradle-plugin/`, a Java Gradle build for the `java-formatter` plugin that runs the binary from a Gradle build, `maven-plugin/`, a Maven build for the `java-formatter-maven-plugin` that does the same from a Maven build, and `packaging/arch/PKGBUILD`, a `java-formatter-git` package that installs the binary and its shell completions.

CI is `.github/workflows/ci.yml`: `cargo xtask check`, a build on the `rust-version` toolchain, a `wasm32-unknown-unknown` build of the library without its default feature, `cargo xtask gradle-plugin`, and `cargo xtask maven-plugin`. It does not build the Arch package, so check a PKGBUILD change with `makepkg`. The PKGBUILD leaves `cargo` out of `makedepends` so a toolchain installed by `rustup.sh`, which pacman cannot see, builds it without `makepkg -s` pulling in the `rust` package. `.github/workflows/fuzz.yml` runs the hour-long `java_format` fuzz campaign nightly and on demand. `.github/workflows/release.yml` builds the binaries of a `v*` tag, which must match the version in `Cargo.toml`, and publishes the Linux and Windows ones as a GitHub release; the macOS ones, whose runners can queue for hours, are attached when they finish. Run by hand it only builds. The build steps are in `build-binaries.yml`. `master` always carries the version of the next release; the `release` skill has the steps.

`.cargo/config.toml` builds everything but WebAssembly with `-C target-cpu=native`, so `cargo build`, `cargo test` and `cargo install --path` tune the binary to the machine that compiles it. An exported `RUSTFLAGS` replaces that setting, so the PKGBUILD appends the flag to the one `makepkg` exports, and `cargo install --git`, which never reads a package's own config, needs `RUSTFLAGS="-C target-cpu=native"` as the README shows. `RUSTFLAGS=""` builds a portable binary. The workflows set `RUSTFLAGS` to `-C target-cpu=generic`: runners differ in CPU, and a proc macro that one built with `native` and `rust-cache` restored on another kills `rustc` with SIGILL.

## Features

The default feature `cli` holds the binary, configuration discovery, git and the source-tree, jar and JDK indexes. Without it the library formats strings (`format_file`, `Style::with_settings`, `ConfigFile::parse`) and builds for WebAssembly. `.claude/rules/code-style.md` says what belongs behind it.

## Pipeline

- **Java:** `java::lexer` → `java::parser` (a lossless CST) → `java::rewrite` (import plan, `final` plan, paragraphs) → `java::format` (CST to `doc::Doc`) → `doc::printer` (fits the width) → `java::verify` (safety check).
- **Other files:** `gradle/` and `maven/` format line- and tree-wise.
- **IDE styles:** `config::import` turns an IntelliJ scheme or Eclipse formatter profile into a `java-formatter.toml` for `--import-style`.
- **Dependencies:** `dependencies/` resolves a project's jars from its build files and the local caches, and lists the JDK's packages from its `ct.sym`, for `java.dependency-annotations` and `java.wildcard-imports`. `java::packages` combines them with the source tree into the package lists, and the member types of static on-demand imports, that the wildcard rewrite and the verifier resolve names against.
- **Entry points:** `format_file` in `src/lib.rs` handles BOM and line endings and dispatches by `FileKind`. `runner` walks the tree and formats files in parallel.
- **Line ranges:** `--lines` and `--git-diff` put a `lines::LineSet` in `Context`. `java::format` then splices the formatted touched items into the source (`format/ranges.rs`), and other kinds are formatted whole or not at all.

## Invariants

- Lexing is lossless: tokens plus trivia rebuild the input byte for byte.
- Output is safe. The formatted output reparses, its token stream equals the input's after the enabled rewrites, and its comments are the same multiset, a Javadoc reflowed by `java.javadoc-reflow` compared by its words and verbatim lines. Anything else is `Error::UnsafeFormat`, and the file is left alone.
- Formatting is idempotent under every profile in `tests/support/profiles.rs`.
- There are no comments in any Rust source. `cargo xtask no-comments` enforces this, and a PostToolUse hook runs it after every edit.
- Rust is formatted with `rust-formatter`, never `cargo fmt`.

## Commands

| Command | Purpose |
| --- | --- |
| `cargo nextest run` | All tests except the javac differential |
| `cargo nextest run --run-ignored only` | The javac differential (`tests/javac_tests.rs`) |
| `cargo xtask check` | nextest, doc tests, clippy `-D warnings`, the golden and style-import tests and clippy again without the `cli` feature, `rust-formatter --check`, no-comments |
| `cargo xtask corpus <dirs…> [--profile NAME] [--set KEY=VALUE…] [--javac [--classpath CP]]` | Format real trees under every profile, with the runner's indexes; failures go to `corpus-failures/`. `--set` overrides a setting on every profile, `--javac` also compares class files |
| `cargo xtask fuzz --seconds N [--target T]` | Run the fuzz targets, seeding each from `tests/fixtures` and `tests/regressions` |
| `UPDATE_EXPECT=1 cargo nextest run --test golden --test import_style` | Regenerate `tests/expected` |
| `JAVA_FORMATTER_PROPTEST_CASES=N cargo nextest run --test properties` | Longer property runs |
| `cargo xtask bump VERSION` | Write the next version everywhere the repository names it, after a release (`.claude/skills/release`) |
| `cargo xtask gradle-plugin` | Build the Gradle plugin and run its TestKit tests (needs JDK 17+) |
| `cargo xtask maven-plugin` | Build the Maven plugin and run its invoker integration tests (needs JDK 17+) |

## Rules

| File | Covers |
| --- | --- |
| `.claude/rules/code-style.md` | Rust style, dependencies, the no-comments check |
| `.claude/rules/errors.md` | The error enum and exit codes |
| `.claude/rules/java-syntax.md` | Lexer, CST and parser |
| `.claude/rules/java-printing.md` | Doc IR, printer, layout and comment placement |
| `.claude/rules/java-rewrites.md` | Imports, modifiers, `final`, braces, literals, and the verifier |
| `.claude/rules/paragraphs.md` | Semantic statement paragraphs |
| `.claude/rules/build-files.md` | Gradle, properties, version catalogs and POMs |
| `.claude/rules/dependencies.md` | Reading annotation element orders and package class lists from a project's dependency jars and the JDK |
| `.claude/rules/configuration.md` | Settings, layers, presets, migrations and importing IDE styles |
| `.claude/rules/cli-runner.md` | CLI flags, the parallel runner and output |
| `.claude/rules/testing.md` | Goldens, properties, fuzzing, corpus sweeps and benches |
| `.claude/rules/gradle-plugin.md` | The Gradle plugin: tasks, wiring, binary lookup and its tests |
| `.claude/rules/maven-plugin.md` | The Maven plugin: goals, default sources, binary lookup and its tests |

User-facing documentation is in `README.md`, `docs/configuration.md`, `docs/style-options.md`, `docs/gradle-plugin.md` and `docs/maven-plugin.md`.

Open work is in `docs/ROADMAP.md`, which indexes `docs/FEATURES.md`, `docs/TESTING.md` and `docs/BUGS.md`. Read it before starting new work. A change that implements an entry deletes it.
