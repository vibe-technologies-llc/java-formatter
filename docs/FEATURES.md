# Features

## Rewrites

- [M] **Static wildcards and module imports under `java.wildcard-imports`.** The static member types an `import static a.B.*` brings in are listed now, so type wildcards beside one change. Two gaps remain.
  - `expand` never replaces a static wildcard with single static imports. That needs the static fields and methods of `B`, inherited ones included, read from class files and sources the way member types are. A single static import shadows every static wildcard for its name, so a method name that two static wildcards both supply must stay on demand, and a name that the file's own classes declare or inherit is not taken from the import at all.
  - A module import (`import module M;`) still leaves every name that reaches the on-demand tier undecidable. Listing it needs the packages `M` exports, and those of the modules it requires transitively: `module-info.sig` in `ct.sym` for the JDK, `module-info.class` or the automatic module name for a jar.
