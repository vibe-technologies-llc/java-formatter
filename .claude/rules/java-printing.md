---
paths:
  - "src/doc/**"
  - "src/java/format/**"
---

# Java printing

## Doc IR

The IR is Wadler/Prettier style, in `src/doc/mod.rs`. Printing follows Prettier's algorithm: a group prints flat if its contents fit in the remaining width, measured up to the first possible line break.

- `Group { broken }`, `Indent(Block | Continuation)`, `Align`.
  - `Align` indents its contents to the column where it starts: the indentation's own text (tabs stay tabs) plus spaces for the rest. Aligned parameter lists use it.
- `Line(Soft | Space | Hard | Fresh | AfterLineComment | Kept)`.
  - `Hard` lines do not force enclosing groups to break; `BreakParent` does. `Isolate` stops that propagation, so a block body inside a lambda argument does not break the argument list.
  - `Fresh` breaks only when the cursor is not already at the start of a line. Own-line comments use it.
  - `Kept` always breaks when printed, but `fits` and `flat_width` measure it as a soft line. A chain kept broken from the source uses it, so enclosing groups measure the chain exactly as they measure one the printer broke itself: were the kept chain a forced-broken group instead, the enclosing groups would see only its first line, and a chain the first pass broke would lay out differently on the second.
  - `AfterLineComment` breaks only while a `//` line suffix is still pending. Every token that follows a trailing line comment in the source gets one, so the comment can never swallow code. A synthesized token, such as a brace from `add-braces`, does not get one.
- `Isolate` wraps every braced body (blocks, class and switch bodies, synthesized braces, split empty braces) and lays it out as if it began its own statement:
  - Its contents print in break mode, so each group inside is measured, whatever the enclosing group chose. An enclosing group that fits up to the body's first hard line is flat, and a switch arm in an `=` initializer would otherwise print flat however wide it is.
  - Its indentation is the deepest indent that is both its own and an ancestor of the indent the current line started at. Each `Indentation` links to its parent for this. An indent that opened on the line holding the `{` without breaking it, such as the continuation of an argument list that stayed flat, therefore adds nothing, and the body sits one block indent in from that line, as a hugged block lambda's does. An indent that did break, such as an argument list broken after `(` or a kept chain link, is the line's own and stays.
  - A body entered in flat mode makes the next group after it remeasure, as a hard line printed in flat mode does, so that group fits against the width that is really left. A body hugged by `Choice` is already in break mode and does not: remeasuring the first argument list after it, in a flat chain that overflows anyway, only splits that one list.
- `LineSuffix` defers text, such as trailing comments, to the end of the line.
  - Block-comment suffixes count toward the width, by their first line only. Line-comment suffixes do not count.
  - A suffix never forces its enclosing group to break, because it prints after the group. A trailing `//` comment adds its own `BreakParent` beside the suffix.
  - A multi-line block comment starts with `FlushSuffixes`, which prints pending block-comment suffixes in front of it, so a deferred `/**/` can never land inside the comment's first line. When nothing separates them from the code before, they lose their leading space, because the next pass reads them as comments before the next token, which add none. A pending `//` suffix breaks the line there instead, and so does a suffix that spans lines, after it: a trailing comment was followed by a line break in the source, and joining the next comment to its last line would make the next pass read both as one inline run and re-indent the one that printed verbatim.
  - A trailing block comment that spans several lines prints verbatim. Re-indenting it would tie its later lines to the indent of whichever group it happened to trail, and that changes between passes.
- `Choice { preferred, fallback }` hugs the last block-like argument (a block lambda or an anonymous class) when the head of the call fits.
- `Fill` packs items as many per line as fit: simple array initialisers (literals and names, with no comments), and the lists `java.argument-wrapping = "fill"` covers.
  - An item that does not fit flat on its line prints broken, and the line breaks after it.
  - The last item is measured together with what follows it up to the next possible break, such as `);` or ` {`, the way a group's fits check is.
  - An item that carries a line suffix ends its line. A trailing block comment floats to the end of its line and is attached to whichever token ends that line on the next pass, so the item that carries it must end the line on both passes.
- `Comment` holds a reflowed Javadoc (`doc::DocComment`). Its width depends on the indentation, which only the printer knows, so the printer lays it out (`DocComment::lines`) from the current column and indentation. In `fits` and `flat_width` it counts as its one-line form when it may take one, and otherwise as `/**` followed by a line break.

## Layout

The defaults are the house style: 4-space indent, 4-space continuation, 120 columns, K&R braces, operators at the start of a wrapped line. The `intellij` preset pins every layout key that the house style changed to the earlier defaults, so `--preset intellij` prints what the earlier defaults printed; the `intellij` profile in `tests/support/profiles.rs` and the `presets/IntelliJ.java` fixture hold it there.

- `java.blank-lines-after-class-header` applies to classes, interfaces and records (`header_blank_lines`). Enum bodies get none, and anonymous class and enum-constant bodies (`anonymous_body`) take `java.blank-lines-after-anonymous-class-header`. With `java.keep-class-header-gap`, `class_body` replaces either count with the source's own gap before the first member, capped at `max-blank-lines`; enum bodies do not go through `class_body`.
- `member_gap` keeps the source's gap, capped at `max-blank-lines`, between two bodyless methods (no block, ending in `;`) under `java.keep-bodyless-method-gaps`.
- `empty_braces` under `java.empty-body = "split"` prints `{`, a hard line and `}` inside `Isolate`. A comment inline before the `}` keeps the joined `{ /* … */ }` form in both modes.
- `header_body` keeps an unbraced `if`/`else`/`for`/`while` body on its header's line under `java.unbraced-body = "same-line"`: `group(indent(line, body))`, with the body's trailing comments detached and printed after the group so a trailing `//` does not break it. It falls back to the next-line layout for an empty statement, a body that contains a hard line or a forced break (a nested `if`/`else`, a block lambda, an own-line comment), and a body after a token that carries a trailing comment, whose line suffix would otherwise move behind the body. `do` bodies always take the next line.
- `java.align-parameters` makes `paren_list` print `(`, then `Align` over the items, one per line, or a `Fill` under `java.argument-wrapping = "fill"`. It applies to parameter and record component lists only; argument lists keep `delimited`.
- `java.local-annotations = "preserve"` keeps a local variable's annotations on their own line when the source had a line break after them; `by-arguments` gives them their own lines when one has a non-empty argument list, whatever the source did. A `for` header's variable always takes `AnnotationLayout::Inline`, because a hard line inside the header would break it.
- `java.space-empty-for-clauses` puts a space, never a line break, after a `for` header's `;` that no clause follows.
- `java.space-before-array-initializer` puts a space between `new T[]` and `{`.

- `delimited` gives argument lists two levels of grouping: first all on one line, then all on the line after the `(` at the continuation indent, otherwise one item per line. Parameter lists (`paren_list`) and `extends`/`implements`/`permits`/`throws` lists (`type_clause`) have one level: all on one line, otherwise one item per line.
- `java.argument-wrapping = "fill"` swaps those for `filled_list`: a `Fill` that starts right after the `(` and whose first separator is a softline, so the first item drops to the next line only when it does not fit after the `(`. Type clauses fill after their keyword. Annotation arguments always use `delimited`.
  - `fills_list` keeps a list on chop when an item contains a hard line or a forced break (block lambdas, anonymous classes, switch expressions, text blocks), when `Choice` hugs its block-like argument, or when it holds any comment other than a trailing block comment.
  - Trailing block comments do not count, and hard lines inside line suffixes do not count either. Those comments float to line ends, so they can move into or out of the list between passes, and a decision that saw them would flip and lose idempotency.
- A binary chain breaks at every operator of the level, with the operator at the end or start per `java.binary-operator-position`.
- A method chain breaks before every `.call()` once the chain has at least two calls and does not fit. A short or capitalised head (`List.of`, `this.x`) stays joined to its first call.
- An integer literal, or a float literal ending in `.`, keeps a space before a following `.` token that has no comment before it (`0 .E`, `1 .toString()`), because joined they lex as a float literal. `token_text` adds it, so every printing path gets it.
- Under `java.keep-chain-breaks`, a chain with a line break before one of its dots and a call at or after it (`source_chain_break`) is printed by `kept_chain`: everything before the first broken link is the head, and a `Kept` line goes before that link and before every later call. It is an ordinary group otherwise, so its breaks never push an enclosing `=` or argument list onto a new line unless an ordinary chain would. A chain the printer broke itself breaks at the same places, which keeps the result idempotent.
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

### Javadoc reflow

With `java.javadoc-reflow`, `java/javadoc.rs` turns each `/**` comment whose later lines all start with `*` into a `DocComment`; `/**/`, `/***` banners and unstarred comments are re-indented as before. `is_doc_comment` judges "starts with `*`" after `trim_start`, exactly as the re-indent path does: were they to disagree, as an ASCII-only trim would on a vertical tab before `*`, the re-indent would turn a comment the verifier does not treat as Javadoc into one it does, and the file would be `UnsafeFormat` (`tests/regressions.rs` holds that case). The user-facing rules are in `docs/style-options.md`. The design:

- **Lines.** The body between `/**` and `*/` is split into lines, one leading `*` stripped from each but the first, and trailing whitespace dropped. An empty first or last line is the frame, not a blank line. A `Scanner` carried across lines marks a line *verbatim* when it starts or ends inside a region (`<pre>`, `<table>`, lists, `<blockquote>`, headings) or a `{@code}`/`{@literal}`/`{@snippet}` span, or when it holds a region tag or a `<li>`-like tag. HTML inside a code span does not count. Verbatim lines print as ` *` plus their content, byte for byte. The verifier uses the same `lines`, so the two always agree on what is verbatim.
- **Structure.** A prose line starting with `@` and a letter starts a block tag section. Within a section, prose lines join into runs, cut by blank lines and verbatim lines; a run splits again before every word starting with `<p>`, and a lone `<p>` is joined to the next word. Words are separated by ASCII whitespace only, as Javadoc separates them, so a no-break space never becomes a line break; a one-line code span is one word with its own spacing.
- **Glue.** A word starting with `@` is glued to the word before it, so it never begins a line, where Javadoc would read it as a block tag. The word after an inline-tag opener (`{@link`) is glued to it, and so are the words after it until its parentheses balance; `java.javadoc-split-inline-tags` drops both of these, but a code span is still one word, because one split over two lines would be verbatim on the next pass. The reference of `@param`, `@throws`, `@exception`, `@see`, `@uses` and `@provides` joins the tag in the paragraph's lead, again through balanced parentheses. With `java.javadoc-align-tags`, leads of consecutive `@param` tags, and of consecutive `@throws`/`@exception` tags, are padded to one width; without it, every lead is followed by one space. `google` turns it off, and the split on.
- **Blank lines.** Between two parts of a section: one when the source had one, when both are paragraphs, or when the second starts with `<p>`. One before the first tag when there is a description, none between tags.
- **Filling** is greedy from a fixed word sequence: `max-width` less the indentation and ` * `. A word wider than that sits alone. Tag paragraphs hang four spaces after their first line, and later paragraphs of a tag are indented four.
- **Why it is idempotent.** Every decision above reads only the word sequence, the verbatim lines, blank lines and where tags start, and the output reproduces all four: prose lines never hold a region or code-span boundary, glued words never start a line, and padding and hanging indents are whitespace. A comment's lines depend only on the indentation, never on the column, except for the one-line form.
- **Placement.** `own_line_docs` (`OwnLine` comments, and those at the end of the file) may print a one-line `/** … */` as one line, decided at print time from the column; whichever way it goes, the comment stays `OwnLine` and its doc already breaks its parents. Elsewhere, `comment_doc` reflows only comments already on several lines, which carry `BreakParent` either way. One-line comments that share a line with code, and trailing comments, which print verbatim when they span lines, are never reflowed, because turning one line into several would change the enclosing groups on the next run.

## Formatter-off regions and broken code

`@formatter:off`/`on` and `java-formatter:off`/`on` regions apply to whole items: members, statements and declarations. A region is decided from token positions; the item's leading comments do not count. An item that overlaps a region is printed verbatim from its first leading comment to its last trailing comment.

`Error` nodes from `--allow-errors` take the same path: `verbatim_span` always returns their span. Member gaps next to a verbatim item keep the source's blank lines.

## Line ranges

With `Context::lines` set (`--lines`, `--git-diff`), `format_tree` calls `Formatter::ranges` (`format/ranges.rs`) instead of printing the unit. The output is the source with some items replaced by their formatted text, and everything else is copied byte for byte.

- **Items.**
  - An item is a top-level declaration, a member, a statement, a `switch` entry, or the import block. In `in_place` mode each import is an item of its own.
  - Its span is `extended_span`: from its first leading comment that is not `TrailingPrevious` to its last trailing comment. `verbatim_span` uses the same span.
  - An item overlaps a range when any line of that span is in the `LineSet`. An item that `verbatim_span` already keeps (an off region or an `Error` node) is skipped.
- **Opening.** Some items can be opened, and their children are then decided one by one:
  - type declarations, to their members (enum constants stay with the enum)
  - methods, constructors and initializers, to their body's statements
  - blocks and `while`/`do`/`for`/`synchronized` bodies
  - both branches of an `if` and its `else if` chain
  - `try`, `catch` and `finally` blocks
  - local classes
  - a labeled statement, to its inner statement
  - `switch` statements, to their entries

  An overlapped item is formatted whole when it cannot be opened, or when a range touches one of its own lines: a line holding one of its tokens outside its openable children, its leading comments, or its trailing comment. Otherwise it is opened, and its header, braces and the gaps between its children stay as they are.
- **Depth.** A formatted item is printed alone, as `item()` would print it, inside `depth` block indents. Each opened level adds one, and `switch` entries add one only with `java.indent-switch-cases`. Its text therefore matches what full formatting prints for it, whatever the source's indentation, and so the result reformats to the same file as the original (`tests/properties.rs`, `tests/regressions.rs` and the `java_format` fuzz target check this).
- **Splicing** (`Selection::splice`):
  - A formatted item always starts and ends its own line. Java whitespace before it on its line, `\r` and form feeds included, is dropped, and a line break goes after it when other source text follows on the same line.
  - A touched import block is preceded by exactly one blank line when anything comes before it, and followed by exactly one when a declaration comes after it. The next line then starts at column 0, as full formatting places it. This matters when all the imports are removed and only their header comment is left, because that comment then belongs to the next item.
  - An item that prints nothing, such as an import block whose imports were all removed, also takes its line break with it.
- **Rewrites.** Plans are still made from the whole tree, so `final` and unused-import decisions see the whole file, but they only reach the output through formatted items. The verifier is unchanged: the untouched text equals the input, which every canonical comparison accepts.
