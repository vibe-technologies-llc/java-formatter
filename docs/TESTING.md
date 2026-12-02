# Testing

## Differentials

- [M] **`cargo xtask corpus --javac`.** Compile each corpus file before and after formatting and compare the class files, as `tests/javac_tests.rs` does for fixtures.
  - **What it needs.** Real trees need their classpath, so the first version should accept a `--classpath` argument and skip files that do not compile before formatting.
  - **Status.** This was in the first plan. The sweep checks safety and idempotence today, but not bytecode equality.

## Fuzzing

- [M] **Longer `java_format` campaigns.** Until the last fix, each 5-minute round still turned up a new non-idempotent input. They were all a few bytes of comments and imports in positions that are not valid Java, and each is now in `tests/regressions/java_format/`.
  - The next step is hour-long runs, with every finding triaged through the `fuzz-and-triage` skill.
  - The entry is done when several consecutive hour-long runs come back clean.
- [S] **Seed from the regressions.** Seed the fuzz corpora from `tests/regressions/<target>/` as well as from `tests/fixtures`, so each run starts from every past finding.
