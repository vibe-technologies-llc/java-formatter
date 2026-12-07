# Features

## Incremental adoption

- [S] **`--changed` and `--since <rev>`.** Format only the files that differ from a git revision: `--changed` takes the working tree and index against `HEAD`, and `--since` takes everything changed since a revision such as `origin/master`. This lets a large codebase adopt the formatter one file at a time instead of in one huge reformat commit.
  - It filters the file list in `runner::collect`. Named paths and the ignore files still apply, and deleted files are skipped.
  - Ask `git` for the list, or use a pure-Rust crate such as `gix` (look up the latest version when adding it). Outside a repository it is a new `Error` variant with its own `code()`, never a silent full run.
  - It works together with `--check`, `--diff` and the Gradle plugin, which could expose it as a `javaFormatter { }` option.
- [M] **`--lines START:END` and `--git-diff`.** Format only the members and statements that overlap the given line ranges, and copy everything else verbatim. `--lines` may be given more than once, and it takes the original file's line numbers. `--git-diff` takes the ranges from the hunks of the same git lookup as `--changed`. Editors need this for "format selection", and teams need it to reformat only the code they touch in existing files.
  - Reuse the verbatim path that formatter-off regions and `--allow-errors` already take (`verbatim_span`, whole items). An item that touches a range is formatted whole, and an item outside every range keeps its source text and the blank lines around it.
  - Rewrites that act on the whole file, such as import sorting and removal, run only when the import block overlaps a range.
  - The verifier still checks the whole file. Add a property test that formatting by ranges and then formatting the whole file gives the same result as formatting the whole file.

## Configuration

- [M] **Import an IntelliJ or Eclipse code style.** Something like `java-formatter --import-style FILE` reads `.idea/codeStyles/Project.xml`, `codeStyleConfig.xml` or an Eclipse formatter XML and prints the matching `java-formatter.toml`. Each setting it cannot map goes in a list on stderr: the setting's name and value, and why it was skipped.
  - Map only to keys that exist: indent, continuation, tabs, width, blank lines, import layout, braces, operator position and `final`. Every unknown option is reported, never guessed.
  - Parse with `quick-xml`, which the POM formatter already uses. A malformed file is `XmlSyntax`.
  - Test it against real exported files from both IDEs, kept under `tests/fixtures`.

## Build tool integration

- [L] **A Maven plugin.** It is the counterpart of `gradle-plugin/`: `format` and `check` goals that run the installed binary with the same binary lookup (a path, then `PATH`, then `$CARGO_HOME/bin` and `~/.cargo/bin`) and the same exit-code handling. Wire `check` to the `verify` phase and an optional `format` to `process-sources`.
  - It is a standalone Maven build under `maven-plugin/`, outside the Cargo workspace, with its own `cargo xtask maven-plugin` task and a CI step, as the Gradle plugin has.
  - The default sources are `src/main/java`, `src/test/java` and the project's `pom.xml`, without anything under `target/`.
  - Document it in `docs/maven-plugin.md` and a new `.claude/rules/maven-plugin.md`.

## Comments

- [L] **Javadoc reflow.** Javadoc is only re-indented today. Wrap the prose of each paragraph to `max-width`, put a blank ` *` line before the block tags, align the descriptions of `@param`, `@return` and `@throws`, and keep `<pre>`, `{@code …}` blocks, tables and lists as they are. A new setting, `java.javadoc-reflow`, would be on in the `google` preset.
  - `verify::comments` compares comments byte for byte. Under this setting it must compare a Javadoc comment by its sequence of words and its verbatim regions instead. That rule must be strict enough that a reflow can never drop or reorder text.
  - Idempotence is the hard part: a reflowed paragraph must reflow to itself under every profile. Give the fuzzer Javadoc-heavy seeds and run a corpus sweep over the JDK sources, which carry a lot of Javadoc.
  - Markdown documentation comments (`///`, JEP 467) need their own rules or must be left alone.

## Layout

- [M] **Argument-list wrapping style.** A setting, `java.argument-wrapping`, with the values `chop` (today's `delimited` behaviour: everything on one line, otherwise one item per line) and `fill` (as many items per line as fit, using `Doc::Fill`, which simple array initialisers already use). It would apply to arguments, parameters and `extends`/`implements`/`permits`/`throws` lists. Check what Eclipse and older Google styles do before deciding which preset uses which value.
  - A comment inside a list, or a block lambda or anonymous class that `Choice` hugs, keeps the list on `chop`.
- [S] **Trailing commas.** A setting, `java.trailing-commas`, with the values `preserve` (today's behaviour), `add` and `remove`. It applies to enum constants and array and annotation initialisers. With `add`, the comma is added only when the list breaks over several lines.
  - The trailing comma is already pulled out of the list (`trailing_comma` in `enum_body`, `trailing` in `brace_list`), so printing it depends only on the setting and whether the group breaks.
  - The verifier drops a trailing comma before `}` on both sides when the setting is not `preserve`.

## Rewrites

- [S] **Remove redundant modifiers.** A setting, `java.remove-redundant-modifiers`. It removes modifiers the JLS already implies:
  - `public`, `abstract` and `static` on interface members
  - `public static final` on interface fields
  - `static` on nested interfaces, enums, records and annotation types
  - `final` on the methods of a `final` class or an enum without constant bodies
  - `private` on enum constructors

  It only removes and never adds. It is planned in `rewrite/` and mirrored in `verify.rs`, as every rewrite is. A modifier with a comment next to it stays.
- [L] **Expand or collapse wildcard imports.** A setting, `java.wildcard-imports`, with the values `preserve`, `expand` and `collapse` (and a threshold, `java.wildcard-threshold`, like IntelliJ's "class count to use import with `*`"). `expand` replaces `import a.b.*` with one import per simple name the file uses from that package. `collapse` turns a group of single-type imports from one package past the threshold into a wildcard.
  - Which names a package holds comes from the source-root index and `dependencies::Library`, which already reads class files from the local Maven and Gradle caches. Add an index of class names per package next to the existing annotation lookup.
  - An import is touched only when every candidate package is fully known. A missing jar, or a name two wildcards could both supply, leaves the imports as they are. As with `java.dependency-annotations`, the result can differ between machines whose caches differ.
  - Collapsing can bring a new name into scope that shadows or conflicts with another one, so collapse only when no other wildcard or same-package type provides that simple name.
  - The verifier compares imports as a set today. It would need to compare the names each import resolves instead.
