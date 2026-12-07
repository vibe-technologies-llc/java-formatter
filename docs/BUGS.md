# Bugs

## Comments

- [S] **A multi-line block comment that starts on the closing line of another one moves between passes.** `class A {/*\nx\n*//*\n*  */\n/*p\n*/}` prints `*  */` unindented on the first pass and ` *  */` on the second, under every profile. Found by the `java_format` fuzzer.

## Broken code

- [M] **`--allow-errors` output is not idempotent around broken enum bodies and modifier lists.** A 5-minute `java_format` run seeded from `tests/fixtures` turns up several within minutes, mostly from the `TrailingCommas*` and `RedundantModifiers*` fixtures with a few bytes damaged, under the `rewrites` and `narrow` profiles: a trailing `,` and `;` of an enum join onto one line on the second pass, a statement left in a broken member gets braces and `final` only on the second pass, or a comment beside a broken member moves into or out of its verbatim text, so its indentation, and with `java.javadoc-reflow` its wrapping, changes on the second pass. Without `--allow-errors` the same inputs are rejected.
