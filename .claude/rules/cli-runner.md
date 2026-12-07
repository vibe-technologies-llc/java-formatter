---
paths:
  - "src/cli.rs"
  - "src/runner.rs"
  - "src/main.rs"
  - "tests/cli.rs"
---

# CLI and runner

- **CLI.** `cli.rs` is the clap definition. `main.rs` runs `runner::run` on a thread with a 256 MiB stack and turns the result into an exit code.
- **Completions.** `--completions SHELL` prints a `clap_complete` script generated from `Cli` itself, so a new flag is completed without further work. `main.rs` handles it before the runner, so no configuration is read. It is `exclusive`: any other argument is a usage error with exit code 2. The flag, not a `completions` subcommand, because a subcommand would shadow a path named `completions`. `packaging/arch/PKGBUILD` installs the bash, fish and zsh scripts.
- **Importing a style.** `--import-style FILE` is `exclusive`, like `--completions`. `runner::execute` handles it first, before any configuration is read, so a broken config or environment cannot block an import. The TOML goes to stdout and `Imported::report` to stderr; the exit code is `0` unless the file is refused.
- **Collecting files.** `runner::collect` walks directories with `ignore`'s parallel walker. It honours `.gitignore`, `.ignore`, the global excludes and `.java-formatter-ignore` unless `--no-ignore` is given. Files named on the command line are always taken, and the list is sorted and deduplicated.
- **`--changed` and `--since REV`.** `git.rs` runs the `git` binary (`LC_ALL=C`, no `gix`) and `runner::execute` filters the collected list with the result, so named paths and ignore files still apply and git only narrows. The repository is the one that contains the current directory; a named path outside it is dropped. `--changed` compares with `HEAD`; `--since` compares with the merge base of `REV` and `HEAD`. Both take `git diff --name-only -z --no-renames --diff-filter=d <base>`, which covers the working tree and the index and skips deleted files, plus `git ls-files --others --exclude-standard -z`, which adds untracked files that are not ignored. Files are matched by their parent directory's canonical path plus their name, so symlinked files compare by their own path. The revision is resolved with `rev-parse --verify --end-of-options`, so it cannot be read as an option. Failures never fall back to a full run: `GitUnavailable`, `NotAGitRepository`, `GitRevisionUnknown` (also an unborn `HEAD`), `GitNoMergeBase` and `GitFailed`. The flags conflict with each other and with `--stdin`. `Repository` builds each `git diff` invocation in one place so line-range support can extend it.
- **Formatting.** Files are formatted on a rayon pool (`--jobs`, defaulting to the number of CPUs) with 256 MiB stacks. Results are reported in path order, so output never depends on scheduling. `parallel_and_serial_runs_produce_the_same_files` checks that `--jobs 1` and `--jobs 8` agree.
- **Annotation indexes.** With `java.sort-annotation-elements` on for any Java file, the runner first finds each such file's source root (`index::source_root`: its directory with the package path stripped, or the directory itself when they do not match) and builds one `AnnotationIndex` per distinct root, inside the pool, before any file is formatted. The indexes are read-only afterwards, so the result does not depend on scheduling, and formatting one file gives the same result as formatting its whole tree. The index walk honours ignore files and parses only files that contain `@interface`. `--stdin` builds the index for the root around `--stdin-filepath`.
- **Dependency libraries.** For files that also have `java.dependency-annotations`, the runner finds the project (`dependencies::project_dir`, the nearest ancestor with a `pom.xml` or Gradle build script) and builds one `Library` per project before formatting. Building resolves the jar list only. Jar directories are listed on the first lookup and class files are read on demand. Both are cached behind a `parking_lot::Mutex`, and a lookup's result depends only on the jars, so scheduling cannot change the output.
- **Writing.** Files are written atomically: a temporary file in the same directory takes the original's permissions and is then renamed over it. A file is written only when it changed.
- **Reporting.**
  - Human output is coloured through `anstream`/`anstyle` (`--color`).
  - JSON output (`--message-format json`) prints one object per file: `path`, `status` and `diff`, or `status: "error"` with `code` and `message`.
  - Errors go to stderr and successful reports to stdout.
- **`--allow-errors`** sets `Context::allow_errors`, which `format_file_with` passes down to the parser and the verifier. Without it a Java syntax error is `JavaSyntax` and the file is untouched.
- **Stdin.** `--stdin` reads one file. `--stdin-filepath` chooses both the language and the configuration directory.
- **Identity.** The program identifies itself by name and version only. No network access, telemetry, user names or e-mail addresses ever appear in requests, defaults, fixtures or generated output.
