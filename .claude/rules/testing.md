---
paths:
  - "tests/**"
  - "fuzz/**"
  - "xtask/**"
  - "benches/**"
---

# Testing

## Test files

- **`tests/golden.rs`** formats every file under `tests/fixtures/{java,encoding,gradle,maven}` and compares the result with `tests/expected`.
  - A fixture's sidecar `<name>.style.toml` is read as a project config file.
  - The expected output must be idempotent.
  - `UPDATE_EXPECT=1` rewrites the expected files. Read every changed expected file before committing it.
- **`tests/javac_tests.rs`** (ignored, needs `javac`) compiles each Java fixture and its formatted output with `javac -g:none`.
  - The class files must be byte-identical.
  - Fixtures with a `final` rewrite on only need to compile, because adding `final` can create constant variables.
  - Java fixtures must therefore be valid, self-contained Java.
- **`tests/properties.rs`** uses the proptest generator in `tests/support/java_gen.rs` to check:
  - lossless lexing
  - safe, idempotent formatting under every profile
  - that paragraphs only add blank lines
  - that the last config layer wins

  `JAVA_FORMATTER_PROPTEST_CASES` sets the case count (default 256). The generator only produces Java that parses; lambdas appear only as arguments.
- **`tests/regressions.rs`** holds every fuzz finding.
  - `CASES` is a list of readable sources, each checked to be safe and idempotent under every profile.
  - It also replays the minimised artifacts in `tests/regressions/java_format/` (first byte picks the profile) and `tests/regressions/java_lossless/` exactly as the fuzz targets do.
  - An `UnsafeFormat` is a failure. Only rejected input (syntax errors) may return an error.
- **`tests/cli.rs`** runs the binary in a sandbox with `HOME` and `XDG_CONFIG_HOME` inside it and the rest of the environment cleared. It covers configuration layering, ignore files, exit codes and JSON output.
- **`tests/docs.rs`** checks that every setting and preset is documented.

## Shared support files

`tests/support/profiles.rs` holds the named style profiles. The property tests, the `java_format` fuzz target and `cargo xtask corpus` all include it with `#[path]`. Add a profile there when a new setting changes layout.

## Fuzzing

`fuzz/` is its own workspace. The targets are:

- `java_lossless`
- `java_format`: its first byte picks the profile. It panics on `UnsafeFormat` or on output that is not idempotent.
- `config_parse`
- `gradle_format`
- `pom_format`

`cargo xtask fuzz` seeds each target's corpus from the fixtures and from `tests/regressions/<target>/`, then runs with `--sanitizer none` and `-timeout=10`, so an input that takes over 10 s fails the run as a crash. That is enough because `unsafe` is forbidden. A crash becomes a file under `tests/regressions/<target>/` before it is fixed; the `fuzz-and-triage` skill has the steps.

## Corpus sweeps and benches

- **Corpus.** `cargo xtask corpus <dirs…>` formats every supported file under every profile, twice. It reports by error code. Rejected input, meaning syntax errors, is counted but does not fail the run. Failing inputs, and the first-pass output, are copied to `corpus-failures/<profile>/<code>/`.
  - The JDK 25 sources, MCP-Reborn, and the POMs in `~/.m2` plus the local Gradle builds are all clean.
- **Benches.** `benches/format.rs` measures a 400-method file and a tree checked with one thread against all cores.
