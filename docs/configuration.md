# Configuration

Each file's settings come from layers, applied from lowest to highest priority. A later layer overrides only the keys it sets.

1. **Built-in defaults** (the `intellij` style).
2. **The global file.** This is `$JAVA_FORMATTER_CONFIG` if set, otherwise `$XDG_CONFIG_HOME/java-formatter/config.toml`, otherwise `~/.config/java-formatter/config.toml`.
3. **`.editorconfig`** files, from the outermost one (or the nearest with `root = true`) down to the file's directory.
4. **Project files.** Every `java-formatter.toml` or `.java-formatter.toml` from the outermost one down to the file's own directory, so the closest file wins. A file with `root = true` stops the search above it. Each file's `[[overrides]]` sections apply right after that file.
5. **`--config-file FILE`.**
6. **`JAVA_FORMATTER_*` environment variables.**
7. **`--preset` and `--set key=value`** on the command line.

A `preset` named in any layer applies just below that layer's own keys.

Settings are resolved for each directory and cached, so one run can format a tree that mixes several configurations.

`--no-config` skips layers 2 to 4; a `--config-file` named explicitly still applies. `--print-config FILE` prints every effective value for `FILE` with the layer it came from:

```
$ java-formatter --print-config src/main/java/App.java
indent-width = 2  # preset google (/work/app/java-formatter.toml)
max-width = 100  # /work/app/java-formatter.toml
java.final-locals = true  # environment
...
```

## Configuration files

```toml
root = true
preset = "google"
max-width = 110

[java]
final-locals = true
import-layout = ["static *", "", "*"]

[maven]
sort-dependencies = true

[[overrides]]
files = ["src/test/**"]
max-width = 140

[overrides.java]
paragraphs = false
```

- `files` takes globs relative to the directory of the file that contains them. A pattern without a `/` matches at any depth (`"*Test.java"`).
- An unknown key is an error that names the closest valid key, so a typo never passes silently.
- A value outside a key's range is also an error. The ranges are listed in [style-options.md](style-options.md).

## EditorConfig

| EditorConfig | Setting |
| --- | --- |
| `indent_style = tab` / `space` | `use-tabs` |
| `indent_size` (or `tab_width` with `indent_size = tab`) | `indent-width`, and `continuation-width` at twice that |
| `max_line_length` | `max-width` |
| `end_of_line = lf` / `crlf` | `line-ending` |

## Ignoring files

Directories are walked in parallel. The walk skips whatever `.gitignore`, `.ignore`, the global Git excludes and `.java-formatter-ignore` exclude; the last uses `.gitignore` syntax. `--no-ignore` turns all of these off. A file named directly on the command line is always formatted, unless `--changed` or `--since` is given and the file is not among the changed ones.
