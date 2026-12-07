---
paths:
  - "src/java/rewrite/**"
  - "src/java/verify.rs"
  - "src/java/format/decl.rs"
---

# Java rewrites and the safety check

Each rewrite is planned from the CST before printing, toggled by its own `java.*` setting, and mirrored in `verify.rs`. A rewrite the verifier does not know about turns every changed file into `UnsafeFormat`.

- **Imports** (`rewrite/imports.rs`). `ImportPlan` lists the sections of first-token indices.
  - Sorting uses `java.import-layout` patterns, longest prefix first, with static and non-static imports matched separately.
  - Exact duplicates are removed.
  - With `remove-unused-imports`, a single-type import is dropped when its simple name appears in no identifier outside the package name and the import declarations (annotations on the package count as uses), and in no word of a `/**` or `///` comment.
  - Wildcard, module and commented imports are never removed. An import counts as commented when:
    - it has an inner comment, or a trailing one as `comments.rs` classifies it: a line comment on its line, or a block comment followed by a newline. A block comment that runs into the next token belongs to that token, or
    - a comment sits directly above it, with no blank line between (`comment_directly_above`).
  - Comments are placed as follows:
    - Comments separated from the first import by a blank line are the file's import header, which stays at the top of the block (`header_comment_count`).
    - The own-line comments of removed imports join that header.
    - Every other comment travels with its import.
  - All of this keeps removal idempotent whichever import sorts first.
  - `in_place` mode applies when the imports are not one contiguous run of declarations, when anything other than a `package` declaration comes before them, or when any of them touches a formatter-off region, including a marker in the last import's trailing comment. That comment is classified as for `commented`: a block comment that runs into the next token belongs to that token, so its marker does not count, because the first pass moves it onto the next declaration's line and the second pass would no longer see it. In that mode:
    - nothing is sorted, removed or moved
    - each import prints where it stands, as an ordinary item
    - gathering them into one block would carry imports across the other declarations or into and out of verbatim text
  - The verifier compares imports as a set.
- **Modifiers**. These are sorted into JLS order (`MODIFIER_ORDER` in `format/decl.rs`), with annotations kept in front. The verifier sorts modifiers before comparing.
- **Redundant modifiers** (`java.remove-redundant-modifiers`, `rewrite/modifiers.rs`).
  - `modifiers::redundant` finds them structurally: it walks every type body (class, interface, enum, record, annotation, anonymous class, enum constant body, local types included) and marks the modifier tokens the JLS implies for each member: interface fields `public static final`; interface methods `public` unless `private`, and `abstract` unless they have a body or are `default`, `static` or `private`; types in an interface `public static`; `abstract` on every interface and annotation interface; nested interfaces, enums, records and annotation types `static` in a class body; `final` on methods of a `final` class, a record, or an enum with no constant body; `private` on enum constructors. Local types cannot be written `static`, so there is nothing to remove there.
  - Removing a modifier never changes whether another one is redundant, so the set is the same for the input and the output. The verifier drops every token of that set on both sides, which is exact: a removed modifier outside it is still `TokensChanged`.
  - The printer (`removed_modifiers` in `format/decl.rs`) removes them per modifier list, all or nothing. The list keeps everything when it overlaps a formatter-off region, or when a comment sits in the trivia of any of its tokens or of the token after it, except the declaration's own comments: anything before its first token, which `item()` has already emitted, other than an `InlineBefore` comment on a first keyword; and, when `sort-modifiers` moves another keyword to the front, the `OwnLine` comments of that keyword, which print above the declaration and are hoisted when it goes. Anything narrower is not idempotent: sorting moves a commented keyword to the front, where its comment reads as the declaration's on the next run.
  - A list whose every keyword would go while an annotation follows them (`public @Nullable String name();`) keeps everything, because that annotation would become a leading one and change layout on the next run.
  - Removing `final` from a method clears `ACC_FINAL`, so `changes_class_files` includes the setting and the javac differential only requires such fixtures to compile. Every other removal leaves the class file as it was.
- **Annotation order** (`java.sort-annotations`, `format/annotations.rs`).
  - Only the leading annotations of a `Modifiers` node move, those before the first keyword. Type annotations after a modifier stay put.
  - A comment that stays where it is printed pins the annotations on both sides of it: a line comment, or a block comment placed `OwnLine` or `InlineBefore`, in the trivia of an annotation's `@` that `item()` has not already emitted. Only the stretches between pinned annotations are sorted. A trailing block comment followed by a newline does not pin, because it becomes a line suffix and moves to the end of the line, so pinning on it would not be idempotent. Comments after the last annotation pin nothing, since they print with that annotation or with the next token.
  - The sort key is built from tokens only, never from comments, which can move: the flat text puts a space after `,` and around `=` and binary operators. `length` sorts by its width, then by name; `alphabetical` sorts by simple name, then by flat text.
  - Annotations with the same name keep their source order: the sort decides the slots a name occupies, and those slots are refilled in source order. `getAnnotationsByType` reports repeated annotations in that order.
  - `AnnotationLayout::Preserve` reads the source's last annotation before sorting.
  - With the setting on, the verifier sorts each leading run, canonicalised one annotation at a time, before comparing. Annotation order reaches the class file, so the javac differential only requires such fixtures to compile.
- **Element order** (`java.sort-annotation-elements`, `rewrite/elements.rs`, `index.rs`).
  - `AnnotationIndex` maps a qualified name (nested types joined with `.`) to its element names in declaration order. A name declared twice with different orders is `Conflicting` and resolves to nothing.
  - The formatter always indexes the file's own tree, and those entries win over the shared index. `java::format` therefore handles annotation types declared in the same file without any index.
  - Each candidate name is looked up through `Sources::find` in a fixed order: the file's own index, the source-root index, the `java.annotation-elements` table, then the project's `dependencies::Library`. The first source that knows the name settles it, `Conflicting` included.
  - Resolution follows Java's precedence: types declared in the file and single-type imports (static included) first, then the same package, then on-demand imports and `java.lang`, then a fully qualified name. A first segment found in the first tier settles the name even when its type is not indexed, so an import from outside the tree is never mistaken for an indexed type. Two candidates in one tier mean the annotation is left alone.
  - A list is reordered only when it has at least two pairs, all `name = value`, with distinct names that the type declares, and no comment on any token after `(`. The plan maps the `(` token to the new order, and `annotation_args` reorders the value docs while the commas stay in place.
  - The verifier compares every all-pairs list of two or more as a sorted multiset of canonicalised pairs. The order reaches the class file, so the javac differential only requires such fixtures to compile.
- **`final`** (`rewrite/finals.rs`).
  - A candidate is any local in statement position that has an initializer, any enhanced-`for` variable, with `final-parameters` any parameter of a method or constructor with a body, and with `final-catch-parameters` any `catch` parameter, multi-catch included.
  - A candidate is rejected when its name is assigned (`=`, a compound assignment, `++`/`--`) anywhere in the enclosing member. Shadowing is deliberately ignored, which errs on the side of not adding `final`.
  - `for (;;)` init variables, resources, pattern bindings and lambda parameters are never touched.
  - Making a local `final` can turn it into a constant variable, so the javac differential only requires such fixtures to compile.
  - When any `final` setting is on (`JavaStyle::adds_final`), the verifier drops every `final` modifier on both sides before comparing. It cannot tell a planned `final` from a stray one, so `finals::plan` alone decides where `final` may appear.
- **Braces** (`java.add-braces`) are synthesized around single-statement bodies. The verifier unwraps single-statement blocks on both sides when it compares.
- **Trailing commas** (`java.trailing-commas`, `Formatter::trailing_comma`). The comma before `}` of an enum, array initialiser or annotation element array is pulled out of the list and printed by that one function.
  - `preserve` prints the source comma. `remove` prints none. `add` prints `,` as plain text, `Doc::if_break` on a list that may stay flat, so only a broken list gets one and a flat list loses one it had. Enum constants forced one per line by hardlines do not mark their group broken, so `ListEnding::Breaks` prints the comma unconditionally; an enum with a `;` is `Terminated` and gets none.
  - A comma with a comment (before it, or trailing it) is always kept, because dropping it would drop the comment.
  - With the setting not `preserve`, the verifier drops a `,` directly before `}` or `;` on both sides.
- **Long suffix** `l` → `L`; the verifier uppercases the suffix on both sides.

`verify::check` builds a canonical token stream for the input and for the output, compares them, compares the comment multisets, and reparses the output, with recovery when `--allow-errors` is on. Tokens of `Error` nodes enter the canonical stream raw, so no rewrite may touch broken code. It runs on every file, because it costs one extra lex and parse.
