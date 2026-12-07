# Bugs

## Layout

- [S] **`java.trailing-commas = "add"` is not idempotent after a wrapped last element with a trailing `//` comment.** `int[] a = {\n 1,\n 10000 + 8 * 60, 10000 + 7 * 60 // c\n};` at `max-width = 60`: the first pass breaks the last element's binary expression over three lines before the added comma, and the second pass joins it again. `java/util/Date.java`, `GregorianCalendar.java`, `JapaneseImperialCalendar.java` and `java/math/BigDecimal.java` of the current OpenJDK sources fail the `narrow` corpus sweep this way.

## Comments

- [S] **A multi-line block comment that starts on the closing line of another one moves between passes.** `class A {/*\nx\n*//*\n*  */\n/*p\n*/}` prints `*  */` unindented on the first pass and ` *  */` on the second, under every profile. Found by the `java_format` fuzzer.

## Broken code

- [M] **`--allow-errors` output is not idempotent around broken enum bodies and modifier lists.** A 5-minute `java_format` run seeded from `tests/fixtures` turns up several within minutes, mostly from the `TrailingCommas*` and `RedundantModifiers*` fixtures with a few bytes damaged, under the `rewrites` and `narrow` profiles: a trailing `,` and `;` of an enum join onto one line on the second pass, a statement left in a broken member gets braces and `final` only on the second pass, or a comment beside a broken member moves into or out of its verbatim text, so its indentation, and with `java.javadoc-reflow` its wrapping, changes on the second pass. Without `--allow-errors` the same inputs are rejected.
