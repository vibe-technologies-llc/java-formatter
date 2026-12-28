# java-formatter

`java-formatter` is a fast, parallel formatter for Java sources, Gradle build scripts and Maven POMs, written in Rust. It reformats code to a configurable style of its own by default, with `tecnio`, `intellij`, `google` and `aosp` presets; `intellij` keeps the defaults of earlier versions. It never changes what the code means: every file is checked before it is written.

It handles all of modern Java, including:

- records and compact constructors
- sealed and non-sealed types with `permits`
- switch expressions and pattern matching (type, record and guarded patterns)
- text blocks, `var` and unnamed `_` variables
- module declarations

## What it does

### Java

- **Layout.** Line wrapping to a width, for argument and parameter lists, binary and ternary expressions, method chains, lambdas, `extends`/`implements`/`permits`/`throws` clauses, annotations, generics and array initialisers. By default a wrapped parameter list lines up under its first parameter, a method chain the source broke stays broken, and a short unbraced `if`, `for` or `while` body stays on its header's line.
- **Spacing.** K&R braces and consistent indentation. Runs of blank lines are trimmed, and the blank lines between members are set to an exact count, so they can be added as well as removed.
- **Imports.** Sorted into configurable groups, with duplicates and unused single-type imports removed. An import mentioned only in Javadoc counts as used. Wildcard imports can be expanded or collapsed, checked against the JDK, the source tree and the project's dependencies.
- **Paragraphs.** Semantic statement paragraphs, like the ones in `rust-formatter`. For example, `a = 5; b = 5; x = a + b; print(x)` becomes `a`, `b` / `x` / `print`.
- **Optional rewrites.** Each of these is a setting you can turn on or off:
  - adding `final` to locals and parameters that are never reassigned (on in the `tecnio` preset)
  - adding braces to single-statement bodies
  - JLS modifier order
  - removing modifiers the JLS already implies, such as `public` on interface methods
  - an uppercase `L` suffix on long literals
- **Comments.** Every comment is preserved. Javadoc is re-indented, or, with `java.javadoc-reflow` (on in the `google` preset), rewrapped to the line width with blank lines before its block tags and its `<pre>` blocks, lists and tables kept as written. `// @formatter:off` / `// @formatter:on` regions are left exactly as written.

### Gradle, Maven and properties

- **Gradle scripts** (`.gradle`, `.gradle.kts`): re-indented and their spacing normalised. Dependency sorting is optional.
- **`gradle.properties` and version catalogs** (`libs.versions.toml`): normalised.
- **Maven POMs** (`pom.xml`, `*.pom`): re-indented and put in canonical element order. Dependency sorting is optional.

### Safety

After a Java file is formatted, the output must parse again. It must also contain the same tokens as the input once the enabled rewrites are accounted for, and exactly the same comments, or, for a rewrapped Javadoc, the same words in the same order and the same verbatim lines. Any file that fails these checks is reported and left untouched. Formatting is idempotent: running it again changes nothing. Both properties are covered by the golden fixtures, property tests and fuzzers, and by sweeps across the full JDK sources.

## Installing

[Releases](https://github.com/vibe-technologies-llc/java-formatter/releases) carry prebuilt binaries for Linux, macOS and Windows, with their checksums in `SHA256SUMS`. They run on any CPU of their architecture.

From a checkout, with Rust 1.98 or newer:

```sh
cargo install --path .
```

Builds are tuned for the CPU that compiles them: `.cargo/config.toml` passes `-C target-cpu=native`, which `cargo build`, `cargo test` and `cargo install --path .` pick up from a checkout. `cargo install --git` does not read a package's own configuration, so pass the flag yourself there:

```sh
RUSTFLAGS="-C target-cpu=native" cargo install --locked --git https://github.com/vibe-technologies-llc/java-formatter java-formatter
```

A binary built this way may not run on an older CPU. For one to copy to other machines, build with `RUSTFLAGS=""`, which replaces the configured flags.

On Arch Linux, `packaging/arch/PKGBUILD` builds a `java-formatter-git` package from `master` that also installs the bash, fish and zsh completions. It adds `-C target-cpu=native` to the `RUSTFLAGS` that `makepkg` exports, since those would otherwise replace the configured flags. It builds with whichever `cargo` is on `PATH`, so a toolchain installed by `rustup.sh` into `~/.cargo/bin` serves and `makepkg -si` never pulls in the `rust` package beside it:

```sh
cd packaging/arch && makepkg -si
```

## Usage

| Command | Effect |
| --- | --- |
| `java-formatter` | Format every supported file under the current directory |
| `java-formatter src build.gradle.kts` | Format these paths |
| `java-formatter --check` | List the files that would change; exit 1 if any |
| `java-formatter --diff` | Print a unified diff instead of writing |
| `java-formatter --changed` | Format only the files that differ from `HEAD` in the working tree or index, plus untracked files |
| `java-formatter --since origin/master` | Format only the files changed since the merge base of `origin/master` and `HEAD`, including uncommitted and untracked files |
| `java-formatter --git-diff` | Format only the members and statements on lines changed since `HEAD`; add `--since REV` to compare with the merge base of `REV` instead |
| `java-formatter --lines 10:24 src/App.java` | Format only the members and statements that overlap lines 10 to 24; repeatable |
| `java-formatter --stdin --stdin-filepath src/App.java` | Format standard input for an editor; the path picks the language and configuration |
| `java-formatter --preset google --set java.final-locals=true` | Override settings for this run |
| `java-formatter --print-config src/App.java` | Show every effective setting and where it came from |
| `java-formatter --import-style .idea/codeStyles/Project.xml` | Print the `java-formatter.toml` matching an IntelliJ code style or Eclipse formatter profile, and list on stderr what it cannot carry over |
| `java-formatter --allow-errors Broken.java` | Format the parts of a Java file that parse and keep each broken statement, member or declaration verbatim |
| `java-formatter --completions fish` | Print the completion script for bash, elvish, fish, powershell or zsh |

Directories are walked and formatted in parallel. The walk honours `.gitignore` and `.java-formatter-ignore`. `--jobs N` limits the number of worker threads.

`--changed` and `--since REV` narrow the file list with `git`, so a large codebase can adopt the formatter one touched file at a time. They look at the repository that contains the current directory, never fall back to a full run, and exit 2 outside a repository, without `git` or for an unknown revision. They combine with `--check`, `--diff` and named paths, and conflict with each other and with `--stdin`.

`--lines START:END` and `--git-diff` format parts of a file and copy the rest byte for byte, for an editor's "format selection" or for reformatting only the code a change touches:

- **What gets formatted.** Lines are the file's own 1-based line numbers, and ranges are inclusive. Each member, statement or `switch` entry that a range overlaps is formatted whole, at the indentation full formatting would give it. When a range lies inside a body, only the innermost members and statements it touches are formatted. The headers, braces and blank lines around them stay as they are. A range that touches a declaration's own line, such as a method signature, a closing brace or its Javadoc, formats that whole declaration.
- **Rewrites.** They apply only inside formatted items: `final`, braces, the long suffix and annotation order. Imports are sorted and pruned only when a range touches the import block. Line endings and the byte order mark stay as the file has them.
- **Build files.** A Gradle script, properties file, version catalog or POM has no members, so it is formatted whole when a range touches it, and left alone otherwise.
- **`--lines`.** It may be repeated. It needs `--stdin` or exactly one named file, and conflicts with `--changed`, `--since` and `--git-diff`. A malformed range, `0`, or an end before the start is a usage error.
- **`--git-diff`.** It takes the ranges from `git diff -U0` against the same base as `--changed` (`HEAD`), or against the merge base with `--since REV`, and narrows the file list like `--changed`. The working-tree side of each hunk counts. A deletion touches the line before it and the line after it. Untracked and newly added files are formatted whole. It conflicts with `--stdin`.

Both work with `--check` and `--diff`. Formatting the whole result afterwards gives the same file as formatting the original whole, which the property tests check under every profile.

A Java file with a syntax error is left untouched and reported, unless `--allow-errors` is given.

Shell completions are generated by the binary. Without a package, write them where each shell looks:

```sh
java-formatter --completions fish > ~/.config/fish/completions/java-formatter.fish
java-formatter --completions zsh > ~/.zfunc/_java-formatter
java-formatter --completions bash > ~/.local/share/bash-completion/completions/java-formatter
```

For zsh, `~/.zfunc` must be on `fpath` before `compinit` runs.

The exit code is `0` on success, `1` when `--check` or `--diff` finds files to change, and `2` on any error. `--message-format json` prints one JSON object per file.

## As a library

The crate is also a library. Its default feature, `cli`, holds the command line, configuration discovery and the indexes of source trees, dependency jars and the JDK. Without it, the formatter works on strings alone and builds for `wasm32-unknown-unknown` with no imports from the host, which suits a plugin or an editor:

```toml
[dependencies]
java-formatter = { git = "https://github.com/vibe-technologies-llc/java-formatter", default-features = false }
```

```rust
use std::path::Path;

use java_formatter::{FileKind, Style, format_file};

let style = Style::with_settings("example", [("preset", "google")])?;
let formatted = format_file(FileKind::Java, "class A{int x;}", &style, Path::new("A.java"))?;
```

`java.wildcard-imports` and `java.dependency-annotations` change nothing without `cli`, because they need the indexes, and `java.sort-annotation-elements` sees only the file itself and `java.annotation-elements`. A program that embeds the library is bound by its licence, AGPL-3.0-only.

## Gradle plugin

`gradle-plugin/` holds a Gradle plugin that runs the formatter in a build. Apply it next to `java`:

```kotlin
plugins {
    java
    id("java-formatter")
}
```

Once applied, `compileJava` formats the Java sources and build files before compiling, and `check` fails on unformatted files. The tasks are `javaFormat` and `javaFormatCheck`. The plugin calls the installed `java-formatter` binary, and the build is configured in a `javaFormatter { }` block. [docs/gradle-plugin.md](docs/gradle-plugin.md) covers applying it, the defaults and every option.

## Maven plugin

`maven-plugin/` holds a Maven plugin, `java-formatter:java-formatter-maven-plugin`, that runs the formatter in a build. Install it with `./mvnw install -Dinvoker.skip` in that directory, then add it to `<build><plugins>`:

```xml
<plugin>
    <groupId>java-formatter</groupId>
    <artifactId>java-formatter-maven-plugin</artifactId>
    <version>0.1.0</version>
    <executions>
        <execution>
            <goals>
                <goal>format</goal>
                <goal>check</goal>
            </goals>
        </execution>
    </executions>
</plugin>
```

The `format` goal formats the Java sources and the POM in `process-sources`, before compiling, and `check` fails the `verify` phase on unformatted files. The plugin calls the installed `java-formatter` binary. [docs/maven-plugin.md](docs/maven-plugin.md) covers installing it, the defaults and every option.

## Configuration

Settings layer from built-in defaults, through a global file, `.editorconfig` and every `java-formatter.toml` between the project root and the file, up to environment variables and `--set`. [docs/configuration.md](docs/configuration.md) describes the layers. [docs/style-options.md](docs/style-options.md) lists every option.

A `java-formatter.toml` at the project root:

```toml
max-width = 100

[java]
final-locals = true
import-layout = ["*", "", "javax.*", "java.*", "", "static *"]

[[overrides]]
files = ["src/test/**"]
max-width = 140
```

## Development

| Command | Effect |
| --- | --- |
| `cargo nextest run` | Unit, golden, CLI, property and docs tests |
| `cargo nextest run --run-ignored only` | The javac differential test, which needs `javac` |
| `cargo xtask check` | Tests, clippy, `rust-formatter --check` and the no-comments check |
| `cargo xtask fuzz --seconds 300` | Every fuzz target, seeded from the fixtures and past findings |
| `cargo xtask corpus ~/src/jdk ~/.m2` | Format real trees under every style profile and report unsafe or unstable output; `--set KEY=VALUE` overrides a setting on every profile, and `--javac --classpath CP` also compares class files |
| `UPDATE_EXPECT=1 cargo nextest run --test golden` | Regenerate the expected golden output |
| `cargo bench` | Single-file and whole-tree benchmarks |
| `cargo xtask gradle-plugin` | Build the Gradle plugin and run its TestKit tests; needs JDK 17+ |
| `cargo xtask maven-plugin` | Build the Maven plugin and run its integration tests; needs JDK 17+ |

[CONTRIBUTING.md](CONTRIBUTING.md) covers how to contribute.

CI (`.github/workflows/ci.yml`) runs `cargo xtask check`, a build on the oldest supported Rust, a WebAssembly build of the library, `cargo xtask gradle-plugin`, `cargo xtask maven-plugin` and an Arch package build of the commit on every push to `master` and every pull request. Pushing a `v*` tag that matches the version in `Cargo.toml` publishes a release (`.github/workflows/release.yml`).

## License

AGPL-3.0-only. See [LICENSE](LICENSE).
