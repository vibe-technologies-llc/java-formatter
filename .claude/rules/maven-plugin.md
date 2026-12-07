---
paths:
  - "maven-plugin/**"
  - "xtask/src/maven_plugin.rs"
  - "docs/maven-plugin.md"
---

# Maven plugin

`maven-plugin/` is a standalone Maven build, written in Java, that builds `java-formatter:java-formatter-maven-plugin` with the goal prefix `java-formatter`. It has its own wrapper in script-only mode (Maven 3.10.2, `distributionSha256Sum` pinned in `.mvn/wrapper/maven-wrapper.properties`) and is not part of the Cargo workspace. User documentation is `docs/maven-plugin.md`. Keep the two in step, and keep the design in step with `gradle-plugin/` (`gradle-plugin.md`).

## Design

- **It shells out.** The goals run the `java-formatter` binary through `ProcessBuilder`. Nothing is reimplemented in Java, so the binary's safety check, configuration layers and ignore files apply unchanged.
- **Finding the binary.** `ExecutableLocator` resolves the binary when the goal executes. A value containing a separator is a path, taken relative to the project base directory. A bare name is searched on `PATH`, then in `$CARGO_HOME/bin` and `~/.cargo/bin`. A miss is `FormatterNotFoundException`, which lists every candidate tried.
- **Failures.** Each failure has its own exception class:
  - `FormatterNotFoundException` (`MojoExecutionException`): the binary is missing
  - `UnformattedSourcesException` (`MojoFailureException`): `--check` exited 1
  - `FormatterFailedException` (`MojoExecutionException`): any other non-zero exit, carrying the exit code and the output
  - `FormatterStartException` and `FormatterInterruptedException` (`MojoExecutionException`): the process could not be started or read, or the wait was interrupted
- **Goals.**
  - `FormatMojo` (`format`, default phase `process-sources`) and `CheckMojo` (`check`, default phase `verify`) share `JavaFormatterMojo`. Both are `threadSafe`.
  - Neither runs unless the POM lists it in an execution. `formatBeforeCompile=false` turns off lifecycle executions of `format` only: an execution whose `MojoExecution.Source` is `CLI` always formats.
  - Every option is a `@Parameter`. The ones that make sense on the command line carry a `java-formatter.*` property; a POM `<configuration>` value overrides it, as Maven always does.
  - `since` becomes `--since REV` and wins over `changedOnly`, which becomes `--changed`, because the two flags conflict. Outside a repository the binary exits 2 and the goal fails with `FormatterFailedException`; it never falls back to formatting everything.
  - Paths are passed after `--`, relative to the base directory, sorted. Paths that do not exist are dropped, because the binary treats a missing path as an error.
  - Output is captured with `--color never`, stdout and stderr merged. `format` logs it at info level, and the check puts it in the exception.
- **Default sources.** The `MavenProject`'s compile and test source roots, minus any under `project.build.directory`, so generated sources are never formatted, plus the project's own `pom.xml`. `sources` replaces them and `additionalSources` adds to them. Every module formats only its own files.
- **Style.** The plugin's Java follows the same no-comments rule as the Rust code, so the descriptor has no descriptions and there is no help goal. Its sources and `pom.xml` are formatted with `java-formatter` itself. `maven-plugin/.java-formatter-ignore` keeps the formatter away from `src/it/`, whose fixtures are deliberately unformatted; the pattern is anchored, so the clones under `target/its/` are still formatted.

## Tests

- **Where.** `maven-invoker-plugin` runs the projects in `src/it/` as real Maven builds against the binary in `target/debug`. Each project's `invoker.properties` sets its goals and expected result, `prebuild.groovy` sets up files the fixture cannot hold, and `verify.groovy` checks `build.log` and the files. `src/it/settings.xml` lets the builds resolve from the developer's local repository first.
- **The binary.** The `cargo-build` profile runs `cargo build --bin java-formatter` in `pre-integration-test` and points `javaFormatterExecutable` at `target/debug/java-formatter`. It is active only when `-DjavaFormatterExecutable=…` is not given, so that property points at another binary and skips the build. `-Dinvoker.skip` skips the integration tests and the build together. The invoker passes the binary to every project as `-Djava-formatter.executable`; projects testing the lookup set `<executable>` in their POM instead.
- **Isolation.**
  - Every test project carries `root = true` in both `.editorconfig` and `java-formatter.toml`.
  - `HOME` and `XDG_CONFIG_HOME` point into `target/it-home`, so a developer's global config never leaks in.
- **Groovy.** The invoker's Groovy is overridden to `groovy.version`, because the version it ships cannot read the class files of the newest JDK. When a new JDK fails the hooks with `Unsupported class file major version`, bump it.
- **Command.** `cargo xtask maven-plugin` runs `./mvnw --batch-mode --no-transfer-progress verify`: compile with `-Xlint:all -Werror`, the descriptor and the integration tests. It needs a JDK 17 or newer. It is not part of `cargo xtask check`.
