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
- `tests/golden.rs` and `tests/import_style.rs` also build with `--no-default-features`, and `cargo xtask check` runs them that way too. Tests that need `Library`, `Jdk` or the binary name `cli` in `required-features`.
- **`tests/javac_tests.rs`** (ignored, needs `javac`) compiles each Java fixture and its formatted output with `javac -g:none`.
  - The class files must be byte-identical.
  - Fixtures with a `final` rewrite on only need to compile, because adding `final` can create constant variables.
  - Java fixtures must therefore be valid, self-contained Java.
- **`tests/properties.rs`** uses the proptest generator in `tests/support/java_gen.rs` to check:
  - lossless lexing
  - safe, idempotent formatting under every profile
  - that formatting by random line ranges and then formatting the whole result equals formatting the whole file, under every profile and with each `java.wildcard-imports` mode
  - that paragraphs only add blank lines
  - that the last config layer wins

  `JAVA_FORMATTER_PROPTEST_CASES` sets the case count (default 256). The generator only produces Java that parses; lambdas appear only as arguments.
  - `wildcard_rewrites_are_safe_and_idempotent` generates import blocks of wildcards, single-type, static and commented imports, static wildcards of listed and unreadable types included, over a fixed package universe and checks `expand` and `collapse` at thresholds 1 to 3.
- **`tests/regressions.rs`** holds every fuzz finding.
  - `CASES` is a list of readable sources, each checked to be safe and idempotent under every profile.
  - Every case and artifact runs with and without `--allow-errors`.
  - It also replays the minimised artifacts in `tests/regressions/java_format/` and `tests/regressions/java_lossless/`. A `java_format` artifact runs under every profile, not only the one its first byte picks, because the pick is the byte modulo the number of profiles and adding a profile moves it; the first byte still picks its wildcard pass.
  - It checks the line-range property on every case, every Java fixture and every `java_format` artifact. Each single line and the whole file is tried as a range, under every profile and, for fixtures, under the sidecar style too. Recovery is used only when the source does not parse without it.
  - An `UnsafeFormat` is a failure. Only rejected input (syntax errors) may return an error.
- **`tests/cli.rs`** runs the binary in a sandbox with `HOME` and `XDG_CONFIG_HOME` inside it and the rest of the environment cleared. It covers configuration layering, ignore files, exit codes and JSON output.
  - The wildcard tests copy the project in `tests/fixtures/wildcards/project` into the sandbox, write its dependency jar into the sandbox's `~/.m2` (`classes::plain_class`, and `classes::class_with_members` for classes with a superclass and `InnerClasses` entries, which the static wildcard fixtures import), and point `JAVA_HOME` at a fake JDK whose `ct.sym` lists a few `java.*` classes as class files without member types. The result of each mode is compared with `tests/expected/wildcards/<mode>/` (`UPDATE_EXPECT=1` rewrites it) and must be stable under `--check`. The golden suites do not read `tests/fixtures/wildcards`.
- **`tests/docs.rs`** checks that every setting and preset is documented.
- **`tests/import_style.rs`** imports each file under `tests/fixtures/import-style` and compares the TOML and the stderr report with `tests/expected/import-style/<fixture>.toml` and `.stderr` (`UPDATE_EXPECT=1` rewrites them). It checks that every output loads back through `ConfigFile::parse` with the same values, and covers each skip reason and refusal on small inline files.
  - The Google IntelliJ and Eclipse files are the last versions published in google/styleguide (removed there in October 2026); `tests/fixtures/import-style/README.md` records the commit and the licence. `codeStyles/` is a hand-written IntelliJ project export.
  - The golden suites read only `java`, `encoding`, `gradle` and `maven`, and no `FileKind` matches these XML names, so the fixtures never reach the formatter.

## Shared support files

`tests/support/profiles.rs` holds the named style profiles. The property tests, the `java_format` fuzz target and `cargo xtask corpus` all include it with `#[path]`. Add a profile there when a new setting changes layout. `default` is the house style, `intellij` is `preset = "intellij"`, which holds the earlier defaults, and `narrow` also turns on `java.align-parameters` with tabs and `fill`.

`tests/support/packages.rs` builds a fixed `Packages` universe (a few `java.*` packages, a `lib.a` package with a package-private class and a class whose static, inner, private and inherited member types a static wildcard brings in, a `lib.b` class with an unreadable superclass, plus the sources passed in). `java.wildcard-imports` is in no profile, because the property tests and the fuzzer run with an empty `Context`, where it does nothing, and its real results depend on the machine's JDK and caches. Instead the property test, the `java_format` fuzz target and the `java_format` regression replays run `expand` and `collapse` (threshold 2) against this universe, and corpus sweeps reach it with `--set`.

## Fuzzing

`fuzz/` is its own workspace. The targets are:

- `java_lossless`
- `java_format`: its first byte picks the profile (`byte % profiles`), and also `expand` or `collapse` for a second pass against the `packages.rs` universe, which includes the input itself; the rest of that byte picks one line for a range (`byte / profiles`). Each input runs with and without `--allow-errors`. It panics on `UnsafeFormat`, on output that is not idempotent, and when formatting that line and then the whole result differs from formatting the whole file.
- `config_parse`
- `gradle_format`
- `pom_format`
- `import_style`: whatever imports must print TOML that `ConfigFile::parse` accepts. It is seeded from `tests/fixtures/import-style`.

`cargo xtask fuzz` seeds each target's corpus from the fixtures and from `tests/regressions/<target>/`, then runs with `--sanitizer none` and `-timeout=10`, so an input that takes over 10 s fails the run as a crash. That is enough because `unsafe` is forbidden. A crash becomes a file under `tests/regressions/<target>/` before it is fixed; the `fuzz-and-triage` skill has the steps.

`.github/workflows/fuzz.yml` runs `cargo xtask fuzz --target java_format --seconds 3600` every night, and any target for any duration by hand (`gh workflow run fuzz.yml -f target=… -f seconds=…`). It keeps each target's corpus in the Actions cache, so every run starts where the last one stopped, and a failing run uploads `fuzz/artifacts/<target>` as the `fuzz-artifacts-<target>` artifact for triage.

## Corpus sweeps and benches

- **Corpus.** `cargo xtask corpus <dirs…>` formats every supported file under every profile, twice. It reports, per profile, the file count, how many files formatting changed, and the count of each outcome by error code. Rejected input, meaning syntax errors, is counted but does not fail the run. Failing inputs, and the first-pass output, are copied to `corpus-failures/<profile>/<code>/`.
  - Each profile builds a `java_formatter::Indexes` over the swept files before formatting, the same type the runner builds, so `java.sort-annotation-elements`, `java.dependency-annotations` and `java.wildcard-imports` see the source roots, project libraries and JDK they see in a real run. Both passes of a file use the same `Context`. `sweeps_read_the_tree_through_the_runner_indexes` checks that a sweep sorts annotation elements from another file of the tree.
  - `--set KEY=VALUE` (repeatable) overrides a setting on top of every selected profile. With any `--set`, each stable file is also formatted under the profile alone, and the report adds how many files the overrides changed.
  - The JDK 25 sources, MCP-Reborn, and the POMs in `~/.m2` plus the local Gradle builds are all clean.
  - `java.wildcard-imports` is clean under every profile, `expand` and `collapse` (and `collapse` at threshold 2 under `default`), with `--javac`, over Apache Commons Text 1.15.0 and jsoup: `src/main/java` and `src/test/java`, dependencies resolved into `~/.m2`, the main classes on the classpath for the test root. On MCP-Reborn it changes nothing, because its Gradle build uses `project(…)`, so its `Library` is incomplete and its own packages are unknown.
  - **`--javac`** (`xtask/src/javac.rs`) adds a bytecode differential for every Java file that is stable and that formatting changed.
    - Files are grouped by source root (`index::source_root`), and each root is mirrored into a scratch *shadow*.
    - Each side compiles as one javac batch: the originals from the shadow, and the formatted copies with `[copies, shadow]` on the source path. Both use `-g:none -implicit:none` and the optional `--classpath`.
    - When the original batch fails, every file javac names is deleted from the shadow and dropped from the batch, and the batch is retried, for up to 32 rounds. Dependents of a broken file then fail in their own files, which is how "skip files that do not compile before formatting" works on a partly compilable tree. Files that javac names on the formatted side are `javac-output-does-not-compile`.
    - The class files must be byte-identical unless `JavaStyle::changes_class_files`, which `tests/javac_tests.rs` uses as well. A differing class is blamed on the file whose path matches its top-level name, or on the whole root when none does.
    - `each_file_gets_its_own_verdict_from_one_batch` (ignored, needs javac) pins every verdict. MCP-Reborn is clean under `default` and `rewrites`.
- **Benches.** `benches/format.rs` measures a 400-method file and a tree checked with one thread against all cores.
