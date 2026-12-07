# Bugs

## Broken code

- [M] **`--allow-errors` output is not idempotent around broken enum bodies and modifier lists.** A 5-minute `java_format` run seeded from `tests/fixtures` turns up several within minutes, mostly from the `TrailingCommas*` and `RedundantModifiers*` fixtures with a few bytes damaged, under the `rewrites` and `narrow` profiles: a trailing `,` and `;` of an enum join onto one line on the second pass, a statement left in a broken member gets braces and `final` only on the second pass, or a comment beside a broken member moves into or out of its verbatim text, so its indentation, and with `java.javadoc-reflow` its wrapping, changes on the second pass. Without `--allow-errors` the same inputs are rejected.

## Lexing

- [S] **`0 .E` is joined into a float literal.** `class A { void f() {0 .E;} }` is refused with `UnsafeFormat` under the default style: the parser accepts `0 .E` as a member access on a literal, and the printer drops the space, so the output lexes `0.E` as one floating-point token. Either the parser should reject a member access on a numeric literal as javac does (`JavaSyntax`), or the printer must keep a space between a numeric literal and a following `.`. Found by the `java_format` fuzz target.
