---
paths:
  - "src/config/**"
  - "docs/configuration.md"
  - "docs/style-options.md"
---

# Configuration

## Settings

- `config/schema.rs::SETTINGS` is the single list of settings. Each entry has a dotted key (`java.final-locals`), a `Kind` with its range or choices, and a default.
- `Style::from_values` turns the resolved map into the typed `Style` that formatters read.
- `Style::with_settings` builds a style from `key=value` pairs. The tests, fuzz targets and xtask profiles use it.

## Layers

`config/mod.rs::Resolver::resolve` applies the layers lowest first:

1. defaults
2. the global file
3. `.editorconfig` chain
4. project files, from the root down, each followed by its `[[overrides]]`
5. `--config-file`
6. environment
7. CLI

A `preset` applies just below the layer that names it. `--no-config` skips layers 2 to 4. The project and editorconfig chains are cached per directory, behind `parking_lot::Mutex`.

## Files

- **Validation.** Unknown keys are `UnknownSetting`, with a Levenshtein suggestion. Bad values are `InvalidSettingValue`, naming the range or the choices.
- **Globs.** Override globs are relative to their file's directory. A pattern without `/` is prefixed with `**/`.
- **Environment.** Variables are looked up for known keys only: `JAVA_FORMATTER_` plus the key upper-cased, with `.` and `-` replaced by `_`. Unrelated `JAVA_FORMATTER_*` variables are ignored.

## Migrations

Configuration files that users already have must keep loading. A renamed or removed key keeps working:

- read the old spelling and map it to the new key
- do not turn the old spelling into an error

A test covers the old shape. A key is only refused when its meaning cannot be carried over, and then the error says what to write instead.

## Adding a setting

Follow `.claude/skills/add-style-option`. `tests/docs.rs` fails until `docs/style-options.md` documents the new key.
