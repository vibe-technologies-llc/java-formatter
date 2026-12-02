# Features

## Annotations

- [M] **Annotation ordering.** Add `java.sort-annotations = "none" | "length" | "alphabetical"`, default `none`, with values in every preset and a profile in `tests/support/profiles.rs`.
  - **`length`.** Orders the declaration annotations in front of a member, class, parameter or local by printed width, shortest first. That gives the stepped look of `@Override` over `@Nullable` over `@SuppressWarnings("unchecked")`. Ties go by name, then by source order.
  - **`alphabetical`.** Orders by simple name, then by printed text.
  - **What may move.** Only the leading run of annotations before the first modifier or the type moves. Type annotations after the modifiers (`public @NonNull String`) stay where they are.
  - **What blocks a sort.** A comment between two annotations ends the sortable run, as it does for imports. Repeated annotations (`@Tag("a") @Tag("b")`) keep their relative order, because `getAnnotationsByType` reports them in source order.
  - **Layout.** Each annotation keeps its line or inline placement under the existing layout rules.
  - **Verifier.** `verify.rs` must compare each leading annotation run as a multiset. Otherwise every reordered file is `UnsafeFormat`.
  - **javac differential.** Annotation order is recorded in the class file, so fixtures with the setting on only need to compile, as with the `final` rewrites.
- [M] **Element ordering inside annotations.** Order the element-value pairs in an annotation (`@Column(nullable = false, name = "id")`) to follow the order in which the annotation type declares its elements (`String name(); boolean nullable();`).
  - The setting is `java.sort-annotation-elements`, off by default.
  - **Where the order comes from.** This entry covers annotation types declared in the same file or in the same source tree.
    - Before formatting, the runner runs a pass over the tree that indexes every `@interface` by qualified name, together with its element order.
    - Each use resolves the annotation's name through the file's package and imports, and through nested types.
    - With `--stdin`, the index comes from the tree around `--stdin-filepath`.
  - **What is left alone.**
    - annotations whose type cannot be resolved, or is ambiguous
    - single-element `value` shorthand
    - element lists with a comment between pairs, or with a duplicate name, which is a compile error
  - **Purity.** Formatting a file then depends on other files. The index must be built once per run and shared read-only across the rayon workers, so parallel and serial runs stay equal. `parallel_and_serial_runs_produce_the_same_files` covers this.
  - **Verifier and javac differential.** The verifier compares each element list as a set of pairs. The javac differential needs a fixture that declares its own annotation type.
- [L] **Element ordering for library annotations.** Extend the previous entry to types outside the source tree: JPA, Jackson, Spring and JUnit annotations.
  - **Preferred source.** Read the element order from the annotation's class file, in the `methods` table, which javac writes in declaration order. The class files would come from the jars in the Maven (`~/.m2`) and Gradle caches.
    - The classpath would be resolved from `pom.xml` or Gradle files without running a build.
    - It needs a pure-Rust class-file reader and a zip reader with `default-features = false`.
  - **Smaller fallback.** A `[java.annotation-elements]` table in the config: `"jakarta.persistence.Column" = ["name", "nullable", …]`.
  - Unresolved types stay untouched.

## Rewrites

- [S] **`java.final-catch-parameters`.** Make catch parameters `final` when they are never reassigned in the handler. This was in the first plan but did not ship. `finals.rs` currently excludes catch parameters outright.

## Modes

- [L] **`--allow-errors`.** Format the parts of a file the parser understands, and keep the broken parts verbatim.
  - **What it needs.** The parser stops at the first error today. Error recovery would have to produce `Error` nodes that the formatter prints verbatim.
  - **Safety check.** The check must then compare the token streams around those nodes, not whole-file equality after reparsing.
  - **Default.** Without the flag, a syntax error still leaves the file untouched.
