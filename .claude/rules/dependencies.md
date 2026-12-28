---
paths:
  - "src/dependencies/**"
---

# Dependencies

`src/dependencies/` serves `java.dependency-annotations` and `java.wildcard-imports`. It finds the element order of annotation types that live in a project's dependencies, and the classes each package of the dependencies and the JDK holds. It never downloads, never runs a build and never fails a run: anything it cannot read is skipped, and an annotation or import it cannot resolve is left alone.

Everything here except the `ClassInfo`, `Nested` and `Found` types needs the `cli` feature. Without it, `unavailable.rs` stands in for `Library` and `Jdk` with uninhabited enums, so `Context::library` can only be `None` and the rewrites need no `cfg` of their own.

- **`Library`** (`library.rs`) holds the jar list of one project.
  - `lookup(qualified)` tries each split of the name into package and nested classes (`a/b/Outer$Inner.class`), longest package first.
  - It returns `Found::Elements`, or `Conflicting` when jars disagree on the order.
  - Results are cached. The jar listing is built once, on first use, and serially: the first lookups happen inside the runner's rayon pool, and a parallel listing inside the `OnceLock` deadlocks when the initialising thread steals another file's lookup while it waits. `first_lookups_from_inside_a_rayon_pool_finish` guards this.
  - `package_members(package)` lists the package's top-level classes (no `$`, no `module-info`/`package-info`, nothing under `META-INF`). The first jar that has a class decides its access: `ACC_PUBLIC` is `Public`, otherwise `Package`, and an unreadable class is `Uncertain`. Each jar is opened once per package, and the result is cached.
  - `class_info(binary)` parses the class file `a/b/Outer$Inner.class` of the first jar that has it, and `has_class(binary)` says whether any jar has it. `java.wildcard-imports` reads member types and supertypes through them.
  - `is_complete()` is false when anything the project declares could not be resolved, so a package list may be short: a Maven artifact or its POM missing from the caches, a parent POM that cannot be read, a `system` scope, the 4,096-artifact cap, or a Gradle build that declares dependencies the scan cannot read (`project(…)`, `projects.…`, `files(…)`, `fileTree(…)`, `kotlin(…)`, `gradleApi()`, `localGroovy()`, or a catalog accessor that matches no alias, `versions` and `plugins` aside). `maven::closure` returns `Jars { paths, complete }`, and `gradle::dependencies` returns `Declared { dependencies, opaque }`. Only `java.wildcard-imports` reads the flag; annotation lookups use whatever jars were found.
- **`Jdk`** (`jdk.rs`) lists the public top-level classes of every package of the JDK in `JAVA_HOME`, or else of the `java` on `PATH` (its canonical path, two directories up). It reads the `release` file for the feature version, maps it to its `ct.sym` letter (`8`, `9`, `A` for 10 … `R` for 27), and takes every `<letters>/<module>/<package path>/<Class>.sig` entry whose letters include it. `ct.sym` lists only exported, accessible API and carries the running JDK's own release, so nothing has to be decompressed from `lib/modules`. A JDK without `ct.sym`, such as JDK 8, or whose list has no `java.lang`, is no JDK. It keeps the archive open and maps every class of the release, nested ones included, to its entry, so `class_info(binary)` reads a `.sig` file on demand: they are class files with the API's `InnerClasses` attribute. `with_classes` gives an in-memory JDK class bytes for tests.
- **`classfile.rs`** reads only what it needs: the constant pool, the access flags (`ACC_ANNOTATION`, and `ACC_PUBLIC` for `is_public`) and the methods table. javac writes that table in declaration order. Elements are the abstract, non-static methods. `class_info` reads the class's own name, its superclass and interfaces, and the `InnerClasses` entries that have an outer class and a name (anonymous and local classes have neither); `ClassInfo::members` keeps those whose outer class is the class itself, and `canonical` follows the entries' outer classes to turn a binary name into a canonical one. Every read is bounds-checked, and a class over 1 MiB is skipped.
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
