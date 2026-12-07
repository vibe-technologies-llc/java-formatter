# Configuration

Each file's settings come from layers, applied from lowest to highest priority. A later layer overrides only the keys it sets.

1. **Built-in defaults**, described in [style-options.md](style-options.md). `preset = "intellij"` brings back the defaults of earlier versions.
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
| `indent_size` (or `tab_width` with `indent_size = tab`) | `indent-width`, and `continuation-width` at the same width |
| `max_line_length` | `max-width` |
| `end_of_line = lf` / `crlf` | `line-ending` |

## Importing an IDE code style

`--import-style FILE` reads an IntelliJ IDEA code style or an Eclipse formatter profile and prints the matching `java-formatter.toml` on standard output. Every option in the file that it cannot carry over goes to standard error, one line each, with the option's name, its value and the reason:

```
$ java-formatter --import-style .idea/codeStyles/Project.xml > java-formatter.toml
skipped KEEP_BLANK_LINES_BEFORE_RBRACE = "0": java-formatter has no matching setting
skipped <codeStyleSettings language="kotlin">: it applies to kotlin, not Java
```

The exit code is `0` even when options were skipped. The flag takes no other arguments.

It accepts:

- **An IntelliJ scheme**: `.idea/codeStyles/Project.xml`, or a scheme exported with *Settings | Editor | Code Style | Scheme | Export | IntelliJ IDEA code style XML*. Java options come from `<codeStyleSettings language="JAVA">` (with its `<indentOptions>`) and `<JavaCodeStyleSettings>`. Options written at the top level of the scheme, where older IntelliJ versions put them, apply when the Java sections do not set them; when they do, the top-level copy is listed as overridden. Sections for other languages are listed once each.
- **`.idea/codeStyles/codeStyleConfig.xml`.** With `USE_PER_PROJECT_SETTINGS` on, it reads the `Project.xml` next to it. Otherwise the project uses a scheme kept in the IDE's own settings, so the file carries no settings: that is the error `no-project-code-style`, and the scheme has to be exported from the IDE and imported instead.
- **An Eclipse formatter profile** (*Preferences | Java | Code Style | Formatter | Export*). When the file holds several profiles, the first formatter profile is imported and a note on standard error says so. Clean-up profiles are not read.

Every mapped key is printed, even when its value is java-formatter's default. An option the file leaves out takes the IDE's own default (IntelliJ keeps two blank lines, for example), because IntelliJ exports only the options that differ from it. An option whose value is outside the key's range is skipped and its key is not printed. An option whose value cannot be read, such as a word where a number belongs, is skipped and its key takes the IDE's default, as the IDE itself would.

| IntelliJ | Eclipse (`org.eclipse.jdt.core.formatter.…`) | Key |
| --- | --- | --- |
| `INDENT_SIZE` | `tabulation.size`, or `indentation.size` when `tabulation.char` is `mixed` | `indent-width` |
| `CONTINUATION_INDENT_SIZE` | `continuation_indentation` times the indent | `continuation-width` |
| `USE_TAB_CHARACTER` | `tabulation.char` (`tab` or `space`) | `use-tabs` |
| `RIGHT_MARGIN` | `lineSplit` | `max-width` |
| `LINE_SEPARATOR` |  | `line-ending` |
| `KEEP_BLANK_LINES_IN_CODE` | `number_of_empty_lines_to_preserve` | `max-blank-lines` |
| `BLANK_LINES_AROUND_METHOD` | `blank_lines_before_method` | `java.blank-lines-between-members` |
| `BLANK_LINES_AFTER_CLASS_HEADER` | `blank_lines_before_first_class_body_declaration` | `java.blank-lines-after-class-header` |
| `BLANK_LINES_AFTER_ANONYMOUS_CLASS_HEADER` |  | `java.blank-lines-after-anonymous-class-header` |
| `BLANK_LINES_BEFORE_CLASS_END` | `blank_lines_after_last_class_body_declaration` | `java.blank-lines-before-class-end` |
| `BINARY_OPERATION_SIGN_ON_NEXT_LINE` | `wrap_before_binary_operator` and the per-operator `wrap_before_*` | `java.binary-operator-position` |
| `KEEP_SIMPLE_METHODS_IN_ONE_LINE`, `KEEP_SIMPLE_CLASSES_IN_ONE_LINE`, `KEEP_SIMPLE_BLOCKS_IN_ONE_LINE`, `KEEP_SIMPLE_LAMBDAS_IN_ONE_LINE` | `keep_*_on_one_line` (method body, type, anonymous type, enum, record and annotation declarations, record constructor, code block, if-then, lambda and loop body blocks) | `java.empty-body` |
| `KEEP_CONTROL_STATEMENT_IN_ONE_LINE` | `keep_then_statement_on_same_line`, `keep_else_statement_on_same_line`, `keep_simple_if_on_one_line`, `keep_simple_for_body_on_same_line`, `keep_simple_while_body_on_same_line` | `java.unbraced-body` |
| `ALIGN_MULTILINE_PARAMETERS` |  | `java.align-parameters` |
| `KEEP_LINE_BREAKS` | `join_wrapped_lines`, inverted | `java.keep-chain-breaks` |
| `SPACE_BEFORE_ARRAY_INITIALIZER_LBRACE` | `insert_space_before_opening_brace_in_array_initializer` | `java.space-before-array-initializer` |
| `JD_ALIGN_PARAM_COMMENTS` |  | `java.javadoc-align-tags` |
| `INDENT_CASE_FROM_SWITCH` | `indent_switchstatements_compare_to_switch` | `java.indent-switch-cases` |
| `IF_BRACE_FORCE`, `FOR_BRACE_FORCE`, `WHILE_BRACE_FORCE`, `DOWHILE_BRACE_FORCE` |  | `java.add-braces` |
| `CALL_PARAMETERS_WRAP`, `METHOD_PARAMETERS_WRAP`, `EXTENDS_LIST_WRAP`, `THROWS_LIST_WRAP` | `alignment_for_arguments_in_*` (method invocation, allocation expression, qualified allocation expression, explicit constructor call, enum constant), `alignment_for_parameters_in_*_declaration` (method, constructor), `alignment_for_record_components`, `alignment_for_throws_clause_in_*_declaration` (method, constructor), `alignment_for_superinterfaces_in_*_declaration` (type, enum, record), `alignment_for_permitted_types_in_type_declaration` | `java.argument-wrapping` |
| `GENERATE_FINAL_LOCALS` |  | `java.final-locals` |
| `GENERATE_FINAL_PARAMETERS` |  | `java.final-parameters` |
| `IMPORT_LAYOUT_TABLE` |  | `java.import-layout` |
| `CLASS_COUNT_TO_USE_IMPORT_ON_DEMAND` |  | `java.wildcard-threshold` |

Where one key stands for several IDE options, the others are taken as long as they agree with it and are skipped when they do not:

- `KEEP_BLANK_LINES_IN_DECLARATIONS` must equal `KEEP_BLANK_LINES_IN_CODE`.
- `BLANK_LINES_AROUND_CLASS` and `BLANK_LINES_AROUND_METHOD_IN_INTERFACE` must equal `BLANK_LINES_AROUND_METHOD`.
- `blank_lines_before_member_type` and `blank_lines_before_abstract_method` must equal `blank_lines_before_method`.
- `continuation_indentation_for_array_initializer` must equal `continuation_indentation`.
- The tab width (`TAB_SIZE`; Eclipse's tab width) must equal the indent.
- The four brace options map to `java.add-braces = true` when all of them are *always* and to `false` when none forces braces. Any other mix is skipped.
- `ALIGN_MULTILINE_RECORDS` must equal `ALIGN_MULTILINE_PARAMETERS`, and `JD_ALIGN_EXCEPTION_COMMENTS` must equal `JD_ALIGN_PARAM_COMMENTS`.
- The empty-body options map to `java.empty-body` only when they agree: IntelliJ's `KEEP_SIMPLE_*_IN_ONE_LINE` set is `join`, unset is `split`; Eclipse's `one_line_never` is `split`, and `one_line_if_empty`, `one_line_if_single_item` and `one_line_always` are `join`. Eclipse's `one_line_preserve` is skipped, because java-formatter lays out an empty body the same way whatever the source had. When the rest disagree, all of them are skipped and the key is not printed. The unbraced-body options work the same way, `true` being `same-line`.
- Every binary operator must wrap on the same side. When they disagree, all their options are skipped and `java.binary-operator-position` is not printed.
- The list wrapping options map to `java.argument-wrapping` only when every list that maps agrees. IntelliJ's *Wrap if long* (`1`) and Eclipse's *Wrap where necessary* (`16`) are `fill`; IntelliJ's *Chop down if long* (`5`) and Eclipse's *Wrap all elements, every element on a new line* (`48`) are `chop`. Every other value is skipped with its reason and leaves the vote: *Do not wrap* (IntelliJ `0`, an Eclipse alignment with no wrapping), *Wrap always* (IntelliJ `2`, Eclipse's force bit), an Eclipse indentation other than the default (on column, by one, preserved), and Eclipse's other wrapping styles. When the remaining lists disagree, all of them are skipped and `java.argument-wrapping` is not printed. Absent options vote with their IDE default: nothing for IntelliJ, `fill` for Eclipse. Annotation arguments, which always chop, and Eclipse's superclass alignment, which wraps a single type, are not read.

`IMPORT_LAYOUT_TABLE` becomes a list of patterns: a package entry is `name.*` (or `*` for all other imports), prefixed with `static ` for static imports, and an empty line is `""`. Module import entries are left out, because java-formatter always puts module imports first. A layout with an entry that excludes subpackages cannot be expressed, so the whole table is skipped. `java.wildcard-imports` itself is not set, because IntelliJ applies the class count when it adds or optimises imports, not when it reformats; `NAMES_COUNT_TO_USE_IMPORT_ON_DEMAND` (for static imports) and a non-empty `PACKAGES_TO_USE_IMPORT_ON_DEMAND` are skipped. Eclipse keeps its import order and its on-demand threshold outside the formatter profile, and its brace and `final` options live in clean-up profiles, so none of them is imported.

## Ignoring files

Directories are walked in parallel. The walk skips whatever `.gitignore`, `.ignore`, the global Git excludes and `.java-formatter-ignore` exclude; the last uses `.gitignore` syntax. `--no-ignore` turns all of these off. A file named directly on the command line is always formatted, unless `--changed`, `--since` or `--git-diff` is given and the file is not among the changed ones.

`--lines` and `--git-diff` format only parts of a file, as the README's usage section describes. They read the same configuration as a full run. The only setting they override is `line-ending`, because the lines outside the selection keep the endings the file has.
