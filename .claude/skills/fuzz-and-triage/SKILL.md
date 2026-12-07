---
name: fuzz-and-triage
description: Use to run the fuzzers or to handle a crash they found (a panic, an UnsafeFormat, or non-idempotent output) in java-formatter.
---

# Fuzzing and triage

1. Long campaigns run in CI (`.github/workflows/fuzz.yml`): fetch a failed run's findings with `gh run download <run-id> -n fuzz-artifacts-<target> -D fuzz/artifacts/<target>`, then go on from step 2. Locally, run `cargo xtask fuzz --seconds 300`, or add `--target java_format` for a single target. Corpora are seeded from `tests/fixtures` and from every past finding in `tests/regressions/<target>/`, and artifacts land in `fuzz/artifacts/<target>/`. Both are ignored by Git.
2. Reproduce a crash with `cargo +nightly fuzz run --sanitizer none <target> fuzz/artifacts/<target>/<crash>`. The panic message names the profile and the failure.
3. Minimise it with `cargo +nightly fuzz tmin --sanitizer none <target> <crash>`. `tmin` keeps any crash, not necessarily the original one, so check that the minimised file fails with the same message. Then delta-minimise by hand until the input reads as Java, and work out which rule breaks.
4. For non-idempotence:
   - Format once, then format the result with `--diff` and the same profile's `--set` flags (`tests/support/profiles.rs`) to see the second pass's change.
   - The cause is usually a decision based on source layout that the first pass changes: a comment placement, the first import, or a blank line.
   - Make the decision depend on something formatting preserves.
5. Record the case before fixing it:
   - Copy the minimised artifact, bytes unchanged, to `tests/regressions/<target>/<first 16 hex of its sha1>`. `tests/regressions.rs` replays every file there exactly as the fuzz target does (for `java_format`, the first byte still picks the profile). This applies to `java_format` and `java_lossless`.
   - For a small, readable case, add the source to `CASES` in `tests/regressions.rs` as well, which runs it under every profile, or write a unit test next to the code.
   - Add a golden fixture when the layout itself matters.
   - Keep a corpus file under `corpus-failures/` only while it is being worked on.
6. If the panic is in a dependency, guard against the input before the call, as `error::parse_toml_document` does, and note the guard in the relevant rules file.
7. After the fix, rerun the target for at least as long as it took to find the crash, then run `cargo xtask corpus` to make sure the fix moved nothing else.
