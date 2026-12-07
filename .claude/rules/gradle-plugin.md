---
paths:
  - "gradle-plugin/**"
  - "xtask/src/gradle_plugin.rs"
  - "docs/gradle-plugin.md"
---

# Gradle plugin

`gradle-plugin/` is a standalone Gradle build, written in Java, that publishes the plugin `java-formatter`. It has its own wrapper (Gradle 9.9.3, checksum pinned) and is not part of the Cargo workspace. User documentation is `docs/gradle-plugin.md`. Keep the two in step.

## Design

- **It shells out.** The tasks run the `java-formatter` binary through `ExecOperations`. Nothing is reimplemented in Java, so the binary's safety check, configuration layers and ignore files apply unchanged.
- **Finding the binary.** `ExecutableLocator` resolves the binary at execution time, never at configuration time. A value containing a separator is a path, taken relative to the project directory. A bare name is searched on `PATH`, then in `$CARGO_HOME/bin` and `~/.cargo/bin`. A miss is `FormatterNotFoundException`, which lists every candidate tried.
- **Failures.** Each failure has its own exception class, and every class extends `GradleException`:
  - `FormatterNotFoundException`: the binary is missing
  - `UnformattedSourcesException`: `--check` exited 1
  - `FormatterFailedException`: any other non-zero exit, carrying the exit code and the output
- **Tasks.**
  - `JavaFormat` and `JavaFormatCheck` share `JavaFormatterTask`. Both are `@UntrackedTask`, because the binary reads configuration files Gradle does not see and `javaFormat` rewrites its inputs.
  - Paths are passed after `--`, relative to the project directory, sorted. Paths that do not exist are dropped, because the binary treats a missing path as an error.
  - Output is captured with `--color never`. `javaFormat` logs it at lifecycle level, and the check puts it in the exception.
- **Wiring.**
  - `formatBeforeCompile` and `verifyOnCheck` are wired as `dependsOn(Provider<List<…>>)`, so they stay lazy and configuration-cache safe.
  - Each defaults from a `javaFormatter.*` Gradle property, then `true`.
  - `changedOnly` (default `false`, property `javaFormatter.changedOnly`) passes `--changed`, and `since` (property `javaFormatter.since`) passes `--since`, which wins over `changedOnly` because the flags conflict. `changedLinesOnly` (default `false`, property `javaFormatter.changedLinesOnly`) adds `--git-diff`, which combines with either. All three are task `@Input`s, and the binary does the git work from the project directory.
  - `javaFormatCheck` and every `SourceTask` must run after `javaFormat`.
- **Default sources.**
  - Source sets: the `java` source directories, minus anything under the build directory, so generated code is never formatted and no generator task becomes a dependency.
  - Every project: its own build script and `gradle.properties`.
  - The root project also takes the settings script and `gradle/*.versions.toml`. Projects never overlap.
- **Style.** The plugin's Java follows the same no-comments rule as the Rust code, and its sources are formatted with `java-formatter` itself.

## Tests

- **Where.** `src/test/java/.../JavaFormatterPluginTest.java` runs TestKit builds against the binary in `target/debug`. The `cargoBuild` task builds it first. `-PjavaFormatterExecutable=…` points at another binary and skips that build.
- **Isolation.**
  - Every test project carries `root = true` in both `.editorconfig` and `java-formatter.toml`.
  - `HOME` and `XDG_CONFIG_HOME` point into a temporary directory, so a developer's global config never leaks in.
  - Builds run with `--warning-mode=fail`.
- **Command.** `cargo xtask gradle-plugin` runs `./gradlew build`: compile with `-Werror`, `validatePlugins` and the tests. It needs a JDK 17 or newer. It is not part of `cargo xtask check`.
