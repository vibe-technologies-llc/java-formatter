---
name: corpus-sweep
description: Use after any change to the lexer, parser, printer, rewrites or build-file formatters, or before a release, to sweep java-formatter across large real-world trees under every style profile.
---

# Corpus sweep

1. Gather trees:
   - **JDK sources.** Extract `lib/src.zip` from an installed JDK (`~/.jdks/*/lib/src.zip`) into a scratch directory.
   - **Real projects** on this machine, for example `~/workspace/MCP-Reborn`.
   - **Build files.** `~/.m2/repository` holds `*.pom` files, which are detected as POMs.
2. Run `cargo build --release -p xtask && target/release/xtask corpus <dir>… --out <scratch>/cf`. Use `--profile NAME` to sweep one profile from `tests/support/profiles.rs`. The default is all of them.
   - `--set KEY=VALUE` (repeatable) overrides a setting on top of every profile. Settings that read the project go through it, since they are in no profile: `--set java.wildcard-imports=expand` or `=collapse`, optionally with `--set java.wildcard-threshold=N`. The sweep builds the same indexes the runner does, so point it at trees whose build files and caches resolve (a Maven project after `maven-plugin/mvnw dependency:build-classpath -Dmdep.outputFile=<scratch>/cp`, which fills `~/.m2` and writes the classpath).
   - Set `TMPDIR` to a scratch directory: the `--javac` shadows and copies go under it.
3. Each profile reports the file count, how many files formatting changed, how many the `--set` overrides changed compared with the profile alone, and counts by outcome:
   - `stable` is good.
   - `rejected:<code>` means the input is not valid for the formatter. That is expected only for genuinely broken files.
   - Anything else is a failure. Its input and first-pass output are copied to `<out>/<profile>/<code>/`.
4. For `unsafe-format`, find the lost or changed comment or token. `java::format_unverified` formats without the check, so you can compare the two sides.
5. For `not-idempotent`, run the second pass with `--diff` on the saved `.formatted` file, using the same profile's `--set` flags. Under a setting that reads the project, pipe the file through `--stdin --stdin-filepath <its original path>` instead, so the runner builds the same view of the tree.
6. **Bytecode.** Add `--javac --classpath <jars>` to compile every changed Java file before and after formatting. Point it at the source root (`src/main/java`), not the project directory. A test root (`src/test/java`) also needs the main classes on the classpath: compile `src/main/java` into a scratch directory with `javac -d` and put it first. For MCP-Reborn, the classpath is every jar under `~/.gradle/caches/modules-2/files-2.1` and `~/.gradle/caches/forge_gradle/maven_downloader`. About 800 of its files compile without Forge, and the rest show up as `javac-skipped`.
   - `javac-identical` and `javac-compiles` are good. `javac-compiles` is used for profiles whose rewrites change the class files (`JavaStyle::changes_class_files`).
   - `javac-skipped` files did not compile before formatting.
   - `javac-output-does-not-compile` and `javac-class-files-differ` are formatter bugs. The saved `.formatted` file is the output that javac rejected or that compiled differently.
   - When javac fails without naming any file it was given, the sweep prints its first errors. That usually means a classpath entry is missing.
7. A clean sweep of the JDK 25 sources, MCP-Reborn and the local build files is the standard; keep it clean.
