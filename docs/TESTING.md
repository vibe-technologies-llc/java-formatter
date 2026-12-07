# Testing

## Corpus sweeps

- [S] **Sweep the JDK sources under the new defaults.** The printer and the default style changed since the last JDK sweep: the house style, `Align` and `Kept` lines, and `Isolate` indentation. Only haloperidol and MCP-Reborn have been swept since. Extract `lib/src.zip` and run `cargo xtask corpus` under every profile, as the `corpus-sweep` skill describes.

## Fuzzing

- [M] **Triage the nightly `java_format` campaigns.** `.github/workflows/fuzz.yml` runs an hour of `java_format` every night. Until the last local fix, each 5-minute round still turned up a new non-idempotent input, all a few bytes of comments and imports in positions that are not valid Java.
  - Triage every failed run's `fuzz-artifacts-java_format` artifact through the `fuzz-and-triage` skill.
  - The entry is done when several consecutive nightly runs come back clean.
