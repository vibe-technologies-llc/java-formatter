# Testing

## Fuzzing

- [M] **Longer `java_format` campaigns.** Until the last fix, each 5-minute round still turned up a new non-idempotent input. They were all a few bytes of comments and imports in positions that are not valid Java, and each is now in `tests/regressions/java_format/`.
  - The next step is hour-long runs, with every finding triaged through the `fuzz-and-triage` skill.
  - The entry is done when several consecutive hour-long runs come back clean.

## Corpus sweeps

- [M] **Sweep `java.wildcard-imports` over real trees.** `cargo xtask corpus` formats through `format_file` with an empty `Context`, so it builds no package indexes and the setting does nothing there (nor do the source-root lookups of `java.sort-annotation-elements`). Build the indexes per source root as `runner::Indexes` does, then sweep a Maven project whose dependencies are in `~/.m2` with `--javac` under `expand` and `collapse`: every changed file must still compile, to identical class files.
