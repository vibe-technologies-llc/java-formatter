---
paths:
  - "src/java/rewrite/paragraphs.rs"
  - "src/java/format/stmt.rs"
---

# Statement paragraphs

`java.paragraphs` ports `rust-formatter`'s statement paragraphs to Java. The model is `Paragraphs::next(statement, adjacent, verbatim) -> bool`, which is called for each statement of a block or switch group in order. It returns whether a blank line goes before the statement.

- **Kinds:**
  - `Binding`: `LocalVar`.
  - `Assertion`: an `assert` statement, or an expression statement whose base call starts with `assert` or `verify`, or is `fail`.
  - `Item`: `LocalClass`, which covers local classes, records and interfaces.
  - `Other`: everything else.
- **Different kinds:** adjacent statements of different kinds are separated.
- **Bindings:** within a run of bindings, the group collects every name bound so far.
  - **Combine-two rule:** a binding that reads two or more names of the group starts a new paragraph (`int x = a + b;` after `a` and `b`).
  - **Subject rule:** a single binding initialised with `new …` is set apart when the next binding calls a method on it.
- **Only adds:** the pass only adds blank lines. A pair already apart, separated by a comment, or touching a formatter-off region resets the group and is left alone. `paragraphs_only_add_blank_lines` in `tests/properties.rs` checks this.
- **Ordering:** blank lines from the source (up to `max-blank-lines`) are kept, and the paragraph decision only applies when the source had none.
