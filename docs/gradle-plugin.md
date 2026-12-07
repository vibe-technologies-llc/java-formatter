# Gradle plugin

The `java-formatter` Gradle plugin runs the formatter as part of a Gradle build. Once it is applied, `compileJava` formats the sources before compiling them, and `check` fails when a file is not formatted.

The plugin drives the `java-formatter` binary, so the binary must be installed:

```sh
cargo install --path .
```

## Applying it

The plugin lives in `gradle-plugin/` and is not on the Gradle Plugin Portal. Use it in one of two ways.

**Include the build**, pointing at a checkout of this repository, in `settings.gradle.kts`:

```kotlin
pluginManagement {
    includeBuild("../java-formatter/gradle-plugin")
}
```

**Or publish it to Maven Local** with `./gradlew publishToMavenLocal` in `gradle-plugin/`, then in `settings.gradle.kts`:

```kotlin
pluginManagement {
    repositories {
        mavenLocal()
        gradlePluginPortal()
    }
}
```

Either way, apply it next to `java` in `build.gradle.kts`:

```kotlin
plugins {
    java
    id("java-formatter") version "0.1.0"
}
```

With `includeBuild`, leave out the `version`.

## Tasks

| Task | Effect |
| --- | --- |
| `javaFormat` | Formats the project's files in place |
| `javaFormatCheck` | Fails, listing the files, when any of them would change; writes nothing |

By default:

- every `JavaCompile` task depends on `javaFormat`, so `build` and `compileJava` format first
- `check` depends on `javaFormatCheck`

Other source tasks, such as `javadoc`, run after `javaFormat` whenever both are in the same build. A syntax error, or output that fails the formatter's safety check, fails the task and leaves the file untouched.

## What gets formatted

- **Java sources.** The `java` source directories of every source set. Directories under the build directory are left out, so generated sources stay as they are.
- **Build files.** The project's own `build.gradle`, `build.gradle.kts` and `gradle.properties`.
- **Root project files.** The root project also takes `settings.gradle`, `settings.gradle.kts` and `gradle/*.versions.toml`.

Every project formats only its own files, so a multi-project build applies the plugin in each project that should be formatted. The binary walks the directories itself, honouring `.gitignore` and `.java-formatter-ignore`.

## Configuration

Style settings come from `java-formatter.toml`, `.editorconfig` and the other layers in [configuration.md](configuration.md), exactly as on the command line. The `javaFormatter` block adds the options below.

```kotlin
javaFormatter {
    preset = "google"
    settings.put("java.final-locals", "true")
    configFile = layout.projectDirectory.file("config/java-formatter.toml")
    formatBeforeCompile = false
}
```

| Option | Default | Meaning |
| --- | --- | --- |
| `executable` | `java-formatter` | The binary. A bare name is looked up on `PATH`, then in `$CARGO_HOME/bin` and `~/.cargo/bin`. A path is used as given, relative to the project directory. |
| `source` | see above | Files and directories to format. `source.from(…)` adds to the defaults; `source.setFrom(…)` replaces them. |
| `preset` | unset | `--preset` |
| `settings` | empty | `--set key=value`, one per entry |
| `configFile` | unset | `--config-file` |
| `jobs` | unset | `--jobs` |
| `changedOnly` | `false` | `--changed`: format only the files that differ from `HEAD` or are untracked |
| `since` | unset | `--since REV`: format only the files changed since the merge base of `REV` and `HEAD`; takes precedence over `changedOnly` |
| `changedLinesOnly` | `false` | `--git-diff`: format only the members and statements on changed lines, against `HEAD` or against `since` when that is set |
| `formatBeforeCompile` | `true` | Make every `JavaCompile` task depend on `javaFormat` |
| `verifyOnCheck` | `true` | Make `check` depend on `javaFormatCheck` |

`changedOnly`, `since` and `changedLinesOnly` need `git` on the `PATH` and a project inside a repository, and the task fails otherwise, never formatting everything instead. All three are described in the README's usage section.

Six Gradle properties set the defaults without editing the build:

| Property | Option |
| --- | --- |
| `javaFormatter.executable` | `executable` |
| `javaFormatter.changedOnly` | `changedOnly` |
| `javaFormatter.since` | `since` |
| `javaFormatter.changedLinesOnly` | `changedLinesOnly` |
| `javaFormatter.formatBeforeCompile` | `formatBeforeCompile` |
| `javaFormatter.verifyOnCheck` | `verifyOnCheck` |

For example, `./gradlew javaFormat -PjavaFormatter.since=origin/master` formats only what the current branch touched.

On CI, `./gradlew check -PjavaFormatter.formatBeforeCompile=false` makes the build fail on unformatted files instead of fixing them.

## Compatibility

The plugin targets Java 17 bytecode. It is tested with Gradle 9.9 and works with the configuration cache. Both tasks are untracked: the formatter reads configuration files that Gradle cannot see, and `javaFormat` rewrites its own inputs, so the tasks run every time. The binary is fast enough that this costs little.
