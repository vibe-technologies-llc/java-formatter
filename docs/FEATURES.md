# Features

## Incremental adoption

- [M] **`--lines START:END` and `--git-diff`.** Format only the members and statements that overlap the given line ranges, and copy everything else verbatim. `--lines` may be given more than once, and it takes the original file's line numbers. `--git-diff` takes the ranges from the hunks of the same git lookup as `--changed`. Editors need this for "format selection", and teams need it to reformat only the code they touch in existing files.
  - Reuse the verbatim path that formatter-off regions and `--allow-errors` already take (`verbatim_span`, whole items). An item that touches a range is formatted whole, and an item outside every range keeps its source text and the blank lines around it.
  - Rewrites that act on the whole file, such as import sorting and removal, run only when the import block overlaps a range.
  - The verifier still checks the whole file. Add a property test that formatting by ranges and then formatting the whole file gives the same result as formatting the whole file.

## Rewrites

- [M] **Wildcard imports beside static on-demand imports.** `java.wildcard-imports` leaves alone any name that would reach the on-demand tier of a file with an `import static a.B.*` or a module import, because the member types those bring into scope are not listed. Test files often have one (`import static org.junit.Assert.*`), so their type wildcards never change.
  - List the member types of `B`: its `B$Name` class files, or its nested types in source, plus those it inherits from its superclass and interfaces, which means reading their class files too. A supertype that cannot be read keeps the name undecidable.
  - With that list, `expand` could also replace a static wildcard with single static imports, which needs the static fields and methods as well.
