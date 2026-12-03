---
paths:
  - "src/dependencies/**"
---

# Dependency annotations

`src/dependencies/` serves `java.dependency-annotations`. It finds the element order of annotation types that live in a project's dependencies. It never downloads, never runs a build and never fails a run: anything it cannot read is skipped, and an annotation it cannot resolve is left alone.

- **`Library`** holds the jar list of one project.
  - `lookup(qualified)` tries each split of the name into package and nested classes (`a/b/Outer$Inner.class`), longest package first.
  - It returns `Found::Elements`, or `Conflicting` when jars disagree on the order.
  - Results are cached. The jar listing is built once, in parallel, on first use.
- **`classfile.rs`** reads only what it needs: the constant pool, the access flags (`ACC_ANNOTATION`) and the methods table. javac writes that table in declaration order. Elements are the abstract, non-static methods. Every read is bounds-checked, and a class over 1 MiB is skipped.
- **`repository.rs`** looks artifacts up in the Maven layout (`~/.m2/repository/g/r/p/artifact/version/`) and the Gradle layout (`files-2.1/group/artifact/version/<hash>/`). Every group, artifact, version and classifier must be a plain path segment, so a POM cannot point the lookup outside the caches. Without an exact version, the newest cached version that has the file is used (`version.rs` compares versions Maven-style).
- **`maven.rs`** builds an effective model from a POM:
  - the parent chain, from `relativePath` (default `../pom.xml`) when its coordinates match, else from the cache, at most 16 deep
  - properties and `${…}` interpolation
  - `dependencyManagement`: own entries win over imported BOMs, and those win over nothing
  - dependencies inherited from the parent

  `closure` walks the dependencies breadth-first, nearest first:
  - The project's own `compile`, `provided`, `runtime` and `test` scopes are included.
  - Transitive dependencies are followed only for `compile` and `runtime`, and never when optional.
  - Versions come from the root's managed versions, then the declaration, then the newest cached version.
  - The walk stops at 4,096 artifacts.
- **`gradle.rs`** reads the project's build script and, when the build root differs, the root build script too. The build root is the nearest ancestor with a settings script. It collects:
  - every string literal that parses as `group:artifact[:version[:classifier]]`, which covers `platform(…)` and plugin-applied BOM strings too
  - Groovy and Kotlin `group`/`name`/`version` maps
  - version-catalog accessors (`libs.foo.bar`, `libs.bundles.x`) from the build root's `gradle/*.versions.toml`, matched against aliases with `-` and `_` read as `.`

  Any declared POM-packaged artifact contributes its managed versions, which stands in for `platform()` and the Spring dependency-management plugin.
