# Features

## Incremental adoption

- [M] **`--lines START:END` and `--git-diff`.** Format only the members and statements that overlap the given line ranges, and copy everything else verbatim. `--lines` may be given more than once, and it takes the original file's line numbers. `--git-diff` takes the ranges from the hunks of the same git lookup as `--changed`. Editors need this for "format selection", and teams need it to reformat only the code they touch in existing files.
  - Reuse the verbatim path that formatter-off regions and `--allow-errors` already take (`verbatim_span`, whole items). An item that touches a range is formatted whole, and an item outside every range keeps its source text and the blank lines around it.
  - Rewrites that act on the whole file, such as import sorting and removal, run only when the import block overlaps a range.
  - The verifier still checks the whole file. Add a property test that formatting by ranges and then formatting the whole file gives the same result as formatting the whole file.

## Rewrites

- [M] **Static wildcards and module imports under `java.wildcard-imports`.** The static member types an `import static a.B.*` brings in are listed now, so type wildcards beside one change. Two gaps remain.
  - `expand` never replaces a static wildcard with single static imports. That needs the static fields and methods of `B`, inherited ones included, read from class files and sources the way member types are. A single static import shadows every static wildcard for its name, so a method name that two static wildcards both supply must stay on demand, and a name that the file's own classes declare or inherit is not taken from the import at all.
  - A module import (`import module M;`) still leaves every name that reaches the on-demand tier undecidable. Listing it needs the packages `M` exports, and those of the modules it requires transitively: `module-info.sig` in `ct.sym` for the JDK, `module-info.class` or the automatic module name for a jar.
