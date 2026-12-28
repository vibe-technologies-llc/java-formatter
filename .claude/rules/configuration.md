---
paths:
  - "src/config/**"
  - "docs/configuration.md"
  - "docs/style-options.md"
  - "tests/import_style.rs"
---

# Configuration

## Settings

- `config/schema.rs::SETTINGS` is the single list of settings. Each entry has a dotted key (`java.final-locals`), a `Kind` with its range or choices, and a default.
- `Style::from_values` turns the resolved map into the typed `Style` that formatters read.
- `Style::with_settings` builds a style from `key=value` pairs. The tests, fuzz targets and xtask profiles use it.

## Layers

`config/resolver.rs::Resolver::resolve` applies the layers lowest first:

1. defaults
2. the global file
3. `.editorconfig` chain
4. project files, from the root down, each followed by its `[[overrides]]`
5. `--config-file`
6. environment
7. CLI

A `preset` applies just below the layer that names it. `--no-config` skips layers 2 to 4. `.editorconfig`'s `indent_size` sets `continuation-width` to the same width, as the defaults have it.

## Presets

`config/presets.rs`. Every preset sets the same keys (`every_preset_sets_the_same_keys`): the `LAYOUT_KEYS`, `java.javadoc-reflow`, `java.javadoc-align-tags`, `java.javadoc-split-inline-tags` and the three `final` keys, so a preset named in a lower layer never leaks into one named higher.

- `tecnio` is the defaults plus the three `final` rewrites (`tecnio_is_the_defaults_with_final_insertion`).
- `intellij`, `google` and `aosp` go through `ide_layout`, which pins every layout key the house style changed. Its `Convention` picks the values that differ: `Intellij` takes the earlier defaults, and `GoogleJavaFormat` follows google-java-format, checked against the output of version 1.28 (`java.keep-class-header-gap`, `java.unbraced-body`, `java.space-empty-for-clauses`, `java.local-annotations`; the `presets/GoogleStatements.java` fixture holds them). `intellij` therefore reproduces the output of those defaults, and `"default"` still parses as `intellij`, so a file written when it named the defaults keeps its output. A new layout key that changes the default output joins `LAYOUT_KEYS` and `ide_layout` in the same commit. The project and editorconfig chains are cached per directory, behind `parking_lot::Mutex`.

## Files

- **Validation.** Unknown keys are `UnknownSetting`, with a Levenshtein suggestion. Bad values are `InvalidSettingValue`, naming the range or the choices.
- **Globs.** Override globs are relative to their file's directory. A pattern without `/` is prefixed with `**/`.
- **Environment.** Variables are looked up for known keys only: `JAVA_FORMATTER_` plus the key upper-cased, with `.` and `-` replaced by `_`. Unrelated `JAVA_FORMATTER_*` variables are ignored.

## Migrations

Configuration files that users already have must keep loading. A renamed or removed key keeps working:

- read the old spelling and map it to the new key
- do not turn the old spelling into an error

A test covers the old shape. A key is only refused when its meaning cannot be carried over, and then the error says what to write instead.

## Importing IDE styles

`config/import/` backs `--import-style`. `docs/configuration.md` has the user-facing mapping table; keep the two in step.

- **Shape.** `import_text` parses with the POM reader (`maven::xml::parse`, so malformed XML is `XmlSyntax` and depth is bounded) and dispatches on the root element: `code_scheme`, or `component` holding a `code_scheme`, is IntelliJ (`intellij.rs`); `component` holding `state` is `codeStyleConfig.xml`; `profiles` is Eclipse (`eclipse.rs`). Anything else is `UnknownCodeStyle`. Attribute values are unescaped through `Reader::attribute`.
- **`codeStyleConfig.xml`.** With `USE_PER_PROJECT_SETTINGS` true, the sibling `Project.xml` is read and must itself be a scheme, so a redirect never loops. Otherwise the project's scheme lives in the IDE, and the result is `NoProjectCodeStyle` naming `PREFERRED_PROJECT_CODE_STYLE` (or `Default`).
- **`Mapping`.** Every option goes in as an `Entry`. A later entry with the same name displaces the earlier one, which is skipped as `OverriddenByJava` (an IntelliJ top-level option under a Java section) or `Repeated`. The mappers `take` the entries they understand; `finish` skips whatever is left as `NoSetting` and sorts the skip list by position in the file, so the report reads in document order.
- **Defaults.** An absent option takes the IDE's default (IntelliJ's `CommonCodeStyleSettings`/`JavaCodeStyleSettings`, Eclipse's built-in profile) and its key is still printed: IntelliJ exports only what differs from its defaults. An unreadable value is skipped and the default used; a value outside the key's range is skipped and the key left out (`Mapping::put_int`).
- **One key, several options.** The secondary options are consumed silently when they equal the primary and skipped with a `Shared`, `TabWidth`, `Braces` or `OperatorsDisagree` reason when they do not (`Mapping::covered_if`). Options with no primary, such as IntelliJ's four `KEEP_SIMPLE_*_IN_ONE_LINE` or Eclipse's `keep_*_on_one_line` and same-line options, go through `Mapping::put_agreed`: the key is set when every option yields the same value, and otherwise all of them are skipped with `EmptyBodiesDisagree` or `UnbracedBodiesDisagree`. An option that cannot vote, such as Eclipse's `one_line_preserve` (`PreservesLayout`), is skipped on its own. Nothing is approximated: an IntelliJ import layout entry without subpackages skips the whole table.
- **List wrapping.** `Mapping::put_wrapping` takes each wrap option as a `ListWrap`: a `Wrapping` style, or a `Reason` it cannot map. Unmapped options are skipped on their own and do not vote; the styles that remain set `java.argument-wrapping` when they agree and are all skipped as `WrappingDisagrees` when they do not. IntelliJ's values are `CommonCodeStyleSettings` constants as `CodeStyleSettingsCustomizable.WRAP_VALUES` combines them (`1` wrap if long, `1|4 = 5` chop down, `2` always). Eclipse's are `DefaultCodeFormatterOptions.Alignment` bits: split `16` compact, `48` one per line (the only two mapped), `32`/`64`/`80` other splits; flags `1` force, `2`/`4`/`8` indentation. Any other bit is invalid.
- **Eclipse indentation.** Eclipse swaps its stored sizes by tab policy: the indent is `tabulation.size` under `tab` and `space`, `indentation.size` under `mixed`. `mixed` has no equivalent and is skipped, and `use-tabs` is then not printed. `continuation_indentation` counts indents.
- **Output.** `Imported::toml` writes the keys in `SETTINGS` order, shared keys first and then a `[java]` table, under a `#` line naming the scheme or profile. Only validated values are written (package patterns are checked with `schema::is_identifier`), so the text always loads through `ConfigFile::parse`; `tests/import_style.rs` and the `import_style` fuzz target check that round trip.

## Adding a setting

Follow `.claude/skills/add-style-option`. `tests/docs.rs` fails until `docs/style-options.md` documents the new key.
