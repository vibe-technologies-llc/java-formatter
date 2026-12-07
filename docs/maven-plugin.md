# Maven plugin

The `java-formatter-maven-plugin` runs the formatter as part of a Maven build. Its `format` goal formats the sources before they are compiled, and its `check` goal fails the build when a file is not formatted.

The plugin drives the `java-formatter` binary, so the binary must be installed:

```sh
cargo install --path .
```

## Installing it

The plugin lives in `maven-plugin/` and is not on Maven Central. Install it into your local repository from a checkout of this repository:

```sh
cd maven-plugin
./mvnw install -Dinvoker.skip
```

`-Dinvoker.skip` leaves out the integration tests and the `cargo build` they need. The coordinates are `java-formatter:java-formatter-maven-plugin:0.1.0`.

## Applying it

Add the plugin to `<build><plugins>` in `pom.xml`, with the goals it should run:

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

In a multi-module build, put it in the parent's `<build><plugins>`. Every module inherits it and formats only its own files.

## Goals

| Goal | Default phase | Effect |
| --- | --- | --- |
| `format` | `process-sources` | Formats the project's files in place |
| `check` | `verify` | Fails, listing the files, when any of them would change; writes nothing |

Neither goal runs unless an execution names it. With both, `mvn verify` formats the sources before `compile` and checks them again before the build ends. List only `check` to have the build fail on unformatted files without ever changing them.

Once the plugin is declared in the POM, `mvn java-formatter:format` and `mvn java-formatter:check` run a goal on its own. To use the prefix in a project that does not declare the plugin, add `<pluginGroup>java-formatter</pluginGroup>` to `<pluginGroups>` in `~/.m2/settings.xml`.

A syntax error, or output that fails the formatter's safety check, fails the goal and leaves the file untouched.

## What gets formatted

- **Java sources.** The project's compile and test source roots, `src/main/java` and `src/test/java` by default. Roots under the build directory (`target/`) are left out, so generated sources stay as they are, even when a plugin such as `build-helper-maven-plugin` adds them.
- **The POM.** The project's own `pom.xml`.

The binary walks the directories itself, honouring `.gitignore` and `.java-formatter-ignore`.

## Configuration

Style settings come from `java-formatter.toml`, `.editorconfig` and the other layers in [configuration.md](configuration.md), exactly as on the command line. The plugin's `<configuration>` adds the options below.

```xml
<configuration>
    <preset>google</preset>
    <settings>
        <java.final-locals>true</java.final-locals>
    </settings>
    <configFile>config/java-formatter.toml</configFile>
    <additionalSources>
        <additionalSource>src/it</additionalSource>
    </additionalSources>
</configuration>
```

| Option | Property | Default | Meaning |
| --- | --- | --- | --- |
| `executable` | `java-formatter.executable` | `java-formatter` | The binary. A bare name is looked up on `PATH`, then in `$CARGO_HOME/bin` and `~/.cargo/bin`. A path is used as given, relative to the project directory. |
| `sources` | | see above | Files and directories to format, replacing the defaults |
| `additionalSources` | | empty | Files and directories to format as well as `sources` |
| `preset` | `java-formatter.preset` | unset | `--preset` |
| `settings` | | empty | `--set key=value`, one per child element: the element name is the key |
| `configFile` | `java-formatter.configFile` | unset | `--config-file` |
| `jobs` | `java-formatter.jobs` | unset | `--jobs` |
| `changedOnly` | `java-formatter.changedOnly` | `false` | `--changed`: format only the files that differ from `HEAD` or are untracked |
| `since` | `java-formatter.since` | unset | `--since REV`: format only the files changed since the merge base of `REV` and `HEAD`; takes precedence over `changedOnly` |
| `formatBeforeCompile` | `java-formatter.formatBeforeCompile` | `true` | `format` only. When `false`, an execution bound to the lifecycle does nothing. `mvn java-formatter:format` still formats. |
| `skip` | `java-formatter.skip` | `false` | Both goals do nothing |

A property sets an option from the command line, as in `-Djava-formatter.preset=google`, unless the POM's `<configuration>` sets that option itself, which takes precedence.

`changedOnly` and `since` need `git` on the `PATH` and a project inside a repository, and the goal fails otherwise, never formatting everything instead. Both are described in the README's usage section.

For example, `mvn java-formatter:format -Djava-formatter.since=origin/master` formats only what the current branch touched.

On CI, `mvn verify -Djava-formatter.formatBeforeCompile=false` makes the build fail on unformatted files instead of fixing them.

## Compatibility

The plugin targets Java 17 bytecode and needs Maven 3.9.0 or newer. It is tested with Maven 3.10. Both goals are thread-safe, so `mvn -T` builds modules in parallel.
