# Features

## Annotations

- [L] **Element ordering for library annotations.** Extend `java.sort-annotation-elements` to types outside the file's source root: JPA, Jackson, Spring and JUnit annotations.
  - **Preferred source.** Read the element order from the annotation's class file, in the `methods` table, which javac writes in declaration order. The class files would come from the jars in the Maven (`~/.m2`) and Gradle caches.
    - The classpath would be resolved from `pom.xml` or Gradle files without running a build.
    - It needs a pure-Rust class-file reader and a zip reader with `default-features = false`.
  - **Smaller fallback.** A `[java.annotation-elements]` table in the config: `"jakarta.persistence.Column" = ["name", "nullable", …]`.
  - Unresolved types stay untouched.

## Modes

- [L] **`--allow-errors`.** Format the parts of a file the parser understands, and keep the broken parts verbatim.
  - **What it needs.** The parser stops at the first error today. Error recovery would have to produce `Error` nodes that the formatter prints verbatim.
  - **Safety check.** The check must then compare the token streams around those nodes, not whole-file equality after reparsing.
  - **Default.** Without the flag, a syntax error still leaves the file untouched.
