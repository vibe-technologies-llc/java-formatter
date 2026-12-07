---
paths:
  - "src/doc/**"
  - "src/java/format/**"
---

# Java printing

## Doc IR

The IR is Wadler/Prettier style, in `src/doc/mod.rs`. Printing follows Prettier's algorithm: a group prints flat if its contents fit in the remaining width, measured up to the first possible line break.

- `Group { broken }`, `Indent(Block | Continuation)`.
- `Line(Soft | Space | Hard | Fresh | AfterLineComment)`.
  - `Hard` lines do not force enclosing groups to break; `BreakParent` does. `Isolate` stops that propagation, so a block body inside a lambda argument does not break the argument list.
  - `Fresh` breaks only when the cursor is not already at the start of a line. Own-line comments use it.
  - `AfterLineComment` breaks only while a `//` line suffix is still pending. Every token that follows a trailing line comment in the source gets one, so the comment can never swallow code. A synthesized token, such as a brace from `add-braces`, does not get one.
- `LineSuffix` defers text, such as trailing comments, to the end of the line.
  - Block-comment suffixes count toward the width, by their first line only. Line-comment suffixes do not count.
  - A suffix never forces its enclosing group to break, because it prints after the group. A trailing `//` comment adds its own `BreakParent` beside the suffix.
  - A multi-line block comment starts with `FlushSuffixes`, which prints pending block-comment suffixes in front of it, so a deferred `/**/` can never land inside the comment's first line. A pending `//` suffix breaks the line there instead.
  - A trailing block comment that spans several lines prints verbatim. Re-indenting it would tie its later lines to the indent of whichever group it happened to trail, and that changes between passes.
- `Choice { preferred, fallback }` hugs the last block-like argument (a block lambda or an anonymous class) when the head of the call fits.
- `Fill` packs items as many per line as fit: simple array initialisers (literals and names, with no comments), and the lists `java.argument-wrapping = "fill"` covers.
  - An item that does not fit flat on its line prints broken, and the line breaks after it.
  - The last item is measured together with what follows it up to the next possible break, such as `);` or ` {`, the way a group's fits check is.
  - An item that carries a line suffix ends its line. A trailing block comment floats to the end of its line and is attached to whichever token ends that line on the next pass, so the item that carries it must end the line on both passes.

## Layout

The defaults follow IntelliJ: 4-space indent, 8-space continuation, 120 columns, K&R braces.

- `delimited` gives argument lists two levels of grouping: first all on one line, then all on the line after the `(` at the continuation indent, otherwise one item per line. Parameter lists (`paren_list`) and `extends`/`implements`/`permits`/`throws` lists (`type_clause`) have one level: all on one line, otherwise one item per line.
- `java.argument-wrapping = "fill"` swaps those for `filled_list`: a `Fill` that starts right after the `(` and whose first separator is a softline, so the first item drops to the next line only when it does not fit after the `(`. Type clauses fill after their keyword. Annotation arguments always use `delimited`.
  - `fills_list` keeps a list on chop when an item contains a hard line or a forced break (block lambdas, anonymous classes, switch expressions, text blocks), when `Choice` hugs its block-like argument, or when it holds any comment other than a trailing block comment.
  - Trailing block comments do not count, and hard lines inside line suffixes do not count either. Those comments float to line ends, so they can move into or out of the list between passes, and a decision that saw them would flip and lose idempotency.
- A binary chain breaks at every operator of the level, with the operator at the end or start per `java.binary-operator-position`.
- A method chain breaks before every `.call()` once the chain has at least two calls and does not fit. A short or capitalised head (`List.of`, `this.x`) stays joined to its first call.
- Enum constants go one per line when any constant has arguments, a body or annotations, or when the source already had them on separate lines.
- The closing delimiter's trailing comment goes outside the group (`tok_split`). A `// comment` after `)` therefore never forces the list itself to break.
- A sole element array in annotation arguments hugs the parentheses when no comment sits around it: `@Target({`, the elements one level in, then `})`. Every other argument list goes through `delimited`.

## Comments

`comments.rs` classifies each comment by where it sits relative to its token:

- **TrailingPrevious**: on the previous token's line.
- **InlineBefore**: on the token's own line, before it.
- **OwnLine**: on lines of its own.

A run of block comments that ends on the token's line is all InlineBefore, which keeps the layout idempotent.

- `tok()` prints the leading comments, the token, then its trailing comments.
- `item()` and `take_leading()` emit a statement's or member's own-line comments outside its group. That way a hardline inside a comment cannot cut short the group's fits measurement. Tokens whose comments have been emitted are recorded in `consumed`.
- Javadoc and other `*`-aligned block comments are re-indented. Any other block comment is printed verbatim.

## Formatter-off regions and broken code

`@formatter:off`/`on` and `java-formatter:off`/`on` regions apply to whole items: members, statements and declarations. A region is decided from token positions; the item's leading comments do not count. An item that overlaps a region is printed verbatim from its first leading comment to its last trailing comment.

`Error` nodes from `--allow-errors` take the same path: `verbatim_span` always returns their span. Member gaps next to a verbatim item keep the source's blank lines.
