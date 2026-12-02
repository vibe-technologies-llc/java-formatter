---
name: update-goldens
description: Use when golden tests fail after an intended formatting change, or after adding a fixture under tests/fixtures. Regenerates tests/expected and reviews the diff.
---

# Updating golden output

1. Run `UPDATE_EXPECT=1 cargo nextest run --test golden`. This rewrites `tests/expected/**` from `tests/fixtures/**`, using each fixture's `<file>.style.toml` sidecar when present.
2. Review `git diff -- tests/expected` hunk by hunk. Every change must follow from the intended change. Anything else is a regression, so fix the code rather than accept it.
3. Run `cargo nextest run --test golden` without the variable. It also checks that every expected file is idempotent.
4. For Java fixtures, run `cargo nextest run --run-ignored only --test javac_tests`. Each fixture must still compile, with identical class files unless a `final` rewrite is on.
5. Encoding fixtures (`tests/fixtures/encoding`) are binary in `.gitattributes`, so their CRLF and BOM bytes are what is tested. Check them with `od -c`, not in an editor.
