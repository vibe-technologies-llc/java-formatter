# Testing

## Fuzzing

- [M] **Longer `java_format` campaigns.** Until the last fix, each 5-minute round still turned up a new non-idempotent input. They were all a few bytes of comments and imports in positions that are not valid Java, and each is now in `tests/regressions/java_format/`.
  - The next step is hour-long runs, with every finding triaged through the `fuzz-and-triage` skill.
  - The entry is done when several consecutive hour-long runs come back clean.
