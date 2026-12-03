# Features

## Annotations

- [L] **Element ordering for library annotations.** Extend `java.sort-annotation-elements` to types outside the file's source root: JPA, Jackson, Spring and JUnit annotations.
  - **Preferred source.** Read the element order from the annotation's class file, in the `methods` table, which javac writes in declaration order. The class files would come from the jars in the Maven (`~/.m2`) and Gradle caches.
    - The classpath would be resolved from `pom.xml` or Gradle files without running a build.
    - It needs a pure-Rust class-file reader and a zip reader with `default-features = false`.
  - **Smaller fallback.** A `[java.annotation-elements]` table in the config: `"jakarta.persistence.Column" = ["name", "nullable", …]`.
  - Unresolved types stay untouched.
