# Errors

- `error::Error` is the only error type the library returns. Each failure has its own variant, which carries the typed data that describes it: a path, a line, the expected and found tokens, the setting key. Never add a catch-all such as `Other(String)`. A new failure mode gets a new variant and a new `code()` string.
- `code()` strings are stable. They appear in `--message-format json` output and in the corpus reports.
- Input the formatter cannot handle yields one of these errors, and the file is never touched:
  - `JavaSyntax`, `XmlSyntax`, `TomlSyntax`
  - `UnbalancedDelimiter`, `UnterminatedLiteral`, `NestingTooDeep`

  Output that fails the safety check yields `UnsafeFormat` with an `UnsafeReason`.
- A git lookup that cannot answer is its own error and never a full run: `GitUnavailable`, `NotAGitRepository`, `GitRevisionUnknown`, `GitNoMergeBase`, `GitFailed`. `GitFailed` carries the git arguments and its stderr.
- `--import-style` refuses a file with `XmlSyntax`, `UnknownCodeStyle` (neither IDE format), `NoProjectCodeStyle` (a `codeStyleConfig.xml` that points at an IDE-level scheme) or `NoEclipseProfile` (no formatter profile in the file). Options it cannot map are not errors; they are listed on stderr and the exit code stays `0`.
- Exit codes: `0` when everything is fine, `1` when `--check` or `--diff` found files to change, `2` on any error. A run that hits errors still formats every other file.
- The library never panics on any input. The fuzz targets assert this. A panic in a dependency is guarded against before the call, as with `parse_toml_document`.
