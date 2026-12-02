---
paths:
  - "src/gradle/**"
  - "src/maven/**"
  - "tests/fixtures/gradle/**"
  - "tests/fixtures/maven/**"
---

# Build files

## Gradle scripts (`gradle/lexer.rs`, `gradle/script.rs`)

- One lexer serves the Groovy and Kotlin dialects (`Dialect`). It understands:
  - single, double and triple-quoted strings, and GStrings with `${}` templates (nesting up to 64, then `NestingTooDeep`)
  - Groovy slashy and dollar-slashy strings, and Kotlin raw strings
  - line and block comments, and shebangs
- Formatting works line by line:
  - Lines are re-indented by bracket depth. A line starting with `.`, an operator or `?:` gets continuation indent. A leading `+` gets it only inside `()`/`[]`.
  - Spacing is normalised around `=`, `,` and `{`, and after keywords. Runs of spaces outside literals collapse.
  - Trailing whitespace is trimmed, and blank lines are limited to `max-blank-lines`.
  - Lines inside multi-line strings are never changed.
  - Later lines of a block comment move with its first line.
- `@formatter:off`/`on` regions are kept as written. An unclosed region runs to the end of the file.
- `gradle/sort.rs`: `gradle.sort-dependencies` sorts runs of single-line declarations inside `dependencies {}`, by configuration and then by the coordinate with quotes ignored. A blank line or a comment ends a run. A comment above a run's first entry stays at the top as its header.

## `gradle.properties` and version catalogs

- **`gradle/properties.rs`** writes `key=value` with no spaces around the separator and keeps comments and continuation lines. Escaped trailing spaces (`\ `) survive.
- **`gradle/catalog.rs`** formats `libs.versions.toml` through `toml_edit`, after the input passes `parse_toml_document`'s guard. It normalises spacing and inline tables and keeps every comment. With `gradle.sort-dependencies` on, it also sorts the keys of `versions`, `libraries`, `plugins` and `bundles`, and comments travel with their key.

## Maven POMs (`maven/xml.rs`, `maven/format.rs`, `maven/order.rs`)

- **Parsing.** `quick-xml` reads the POM into a small tree. A BOM, CR and CRLF are normalised before parsing, and form feed is not XML whitespace.
- **Printing.**
  - Elements that only hold text stay on one line.
  - Multi-line text with line breaks on both sides is dedented and re-indented.
  - Mixed content, CDATA, processing instructions, comments and `xml:space="preserve"` subtrees are printed as written.
  - Attributes use double quotes unless the value contains one. They wrap one per line past `max-width`, which matters for the root `xsi:schemaLocation`.
- **Order.** `maven.canonical-order` applies Maven's recommended child order, but only under a `<project>` root and never below `<configuration>`. Comments travel with the element after them.
- **Sorting.** `maven.sort-dependencies` sorts runs by `groupId` then `artifactId`.
- **Depth.** Nesting deeper than 256 is `NestingTooDeep`.
