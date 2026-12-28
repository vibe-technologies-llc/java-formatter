# Style options

Every setting below can be written in a configuration file, set through an environment variable, or set on the command line. [configuration.md](configuration.md) explains how those layers combine.

- **Configuration files**: shared keys go at the top level. `java.*`, `gradle.*` and `maven.*` keys go in the `[java]`, `[gradle]` and `[maven]` tables.
- **Environment**: the variable is `JAVA_FORMATTER_` followed by the key in upper case, with `.` and `-` replaced by `_`. For example, `java.final-locals` becomes `JAVA_FORMATTER_JAVA_FINAL_LOCALS=true`.
- **Command line**: `--set key=value`, as many times as needed. A list is written as comma-separated values.

`tests/docs.rs` checks that this page lists every setting the formatter knows.

## Shared

| Key | Default | Values | Effect |
| --- | --- | --- | --- |
| `indent-width` | `4` | 1–16 | Columns per indentation level. |
| `continuation-width` | `4` | 0–32 | Extra columns for a wrapped line (arguments, operands, `extends` lists, chained calls). |
| `use-tabs` | `false` | bool | Indent with tabs. One tab stands for `indent-width` columns. |
| `max-width` | `120` | 20–1000 | Target line width. Text that cannot be broken (long literals, verbatim regions) may exceed it. |
| `line-ending` | `auto` | `auto`, `lf`, `crlf` | Line endings to write. `auto` keeps the file's own, judged by its first line break. |
| `max-blank-lines` | `1` | 0–10 | The most consecutive blank lines kept anywhere. |

## Java

| Key | Default | Values | Effect |
| --- | --- | --- | --- |
| `java.blank-lines-between-members` | `1` | 0–10 | Blank lines between methods, constructors, nested types and initializers. Blank lines are added as well as removed to reach this count. Consecutive fields keep up to `max-blank-lines` of their own. |
| `java.blank-lines-after-class-header` | `1` | 0–10 | Blank lines after the opening brace of a class, interface or record. Enums and annotation types never get one. |
| `java.blank-lines-after-anonymous-class-header` | `0` | 0–10 | Blank lines after the opening brace of an anonymous class or of an enum constant's body. |
| `java.blank-lines-before-class-end` | `0` | 0–10 | Blank lines before a type's closing brace. |
| `java.keep-class-header-gap` | `false` | bool | Keeps the source's blank lines, up to `max-blank-lines`, after the opening brace of a class, interface, record, annotation type, anonymous class or enum constant's body, instead of the two exact counts above. Enums still never get one. |
| `java.keep-bodyless-method-gaps` | `true` | bool | Between two methods without a body (interface and abstract methods, annotation elements), keeps the source's blank lines, up to `max-blank-lines`, instead of `java.blank-lines-between-members`. |
| `java.binary-operator-position` | `start` | `end`, `start` | Whether a wrapped binary expression ends each line with the operator, or starts the next line with it. |
| `java.empty-body` | `split` | `split`, `join` | An empty pair of braces: the body of a method, constructor, type, anonymous class or lambda, a block, or a `switch`. `split` writes `{` and `}` on two lines; `join` writes `{}`. A body holding only a comment on the line of its braces stays `{ /* … */ }` either way. |
| `java.unbraced-body` | `same-line` | `same-line`, `next-line` | Where the single-statement body of an `if`, `else`, `for` or `while` without braces goes. `same-line` keeps it after the header (`if (done) return;`) while it fits there, and moves it to the next line, indented, when it does not fit, has a comment on its own line, spans several lines, or is an empty `;`. `next-line` always puts it on the next line. A `do` body always goes on the next line. |
| `java.align-parameters` | `true` | bool | A parameter or record component list that does not fit keeps its first item after the `(` and lines the others up under it, one per line, or as many per line as fit with `java.argument-wrapping = "fill"`. With tabs, the alignment is the indentation's tabs followed by spaces. |
| `java.keep-chain-breaks` | `true` | bool | A chain of method calls that the source breaks before a `.` stays broken: from the first such break on, every call goes on its own line, even when the chain would fit on one. A chain the source writes on one line is broken only when it does not fit. |
| `java.space-before-array-initializer` | `false` | bool | Writes `new int[] {1, 2}` instead of `new int[]{1, 2}`. |
| `java.space-empty-for-clauses` | `false` | bool | Writes `for (; ; )` instead of `for (;;)`: a space stands for an empty condition or update. |
| `java.local-annotations` | `preserve` | `preserve`, `inline`, `by-arguments` | Where the annotations of a local variable go. `preserve` keeps them on their own line when the source gives them one. `inline` always puts them on the declaration's line. `by-arguments` gives each its own line when any of them has arguments (`@SuppressWarnings("unchecked")`), and otherwise puts them on the declaration's line. Annotations on a `for` variable always share it. |
| `java.paragraphs` | `true` | bool | Semantic statement paragraphs; see below. |
| `java.javadoc-reflow` | `false` | bool | Rewraps Javadoc comments to `max-width`; see below. |
| `java.javadoc-align-tags` | `true` | bool | With `java.javadoc-reflow`, starts the descriptions of consecutive `@param` tags in one column, and those of consecutive `@throws` and `@exception` tags in another. Off, every tag is followed by a single space. |
| `java.javadoc-split-inline-tags` | `false` | bool | With `java.javadoc-reflow`, lets a line end anywhere inside `{@link …}` and the other inline tags. Off, the tag's name stays with its reference. `{@code …}` and `{@literal …}` are never split. |
| `java.final-locals` | `false` | bool | Adds `final` to local variables and enhanced-`for` variables that are initialised and never reassigned. |
| `java.final-parameters` | `false` | bool | Adds `final` to parameters of methods and constructors with a body that never reassign them. |
| `java.final-catch-parameters` | `false` | bool | Adds `final` to `catch` parameters that the handler never reassigns, including multi-catch parameters. |
| `java.sort-modifiers` | `true` | bool | Orders modifiers as the JLS recommends: `public protected private abstract default static sealed non-sealed final transient volatile synchronized native strictfp`. Annotations stay in front. |
| `java.remove-redundant-modifiers` | `false` | bool | Removes modifiers the JLS already implies: `public`, `static` and `final` on interface fields; `public` on interface methods that are not `private`, and `abstract` on those without a body; `public` and `static` on types declared in an interface; `abstract` on interfaces; `static` on nested interfaces, enums, records and annotation types; `final` on the methods of a `final` class, a record, or an enum none of whose constants has a body; `private` on enum constructors. Annotation interfaces count as interfaces. It never adds a modifier. A declaration with a comment beside or among its modifiers (other than a block comment at the end of a line), or in a formatter-off region, keeps them all, and so does one whose every modifier would go while an annotation follows them (`public @Nullable String name();`). Removing `final` from a method changes its flags in the class file, so reflection reports the method as not final. |
| `java.sort-annotations` | `none` | `none`, `length`, `alphabetical` | Orders the annotations in front of a declaration. `length` puts the shortest first, then goes by name; `alphabetical` goes by simple name, then by text. Only annotations before the first modifier move, a comment between two annotations keeps both of them in place, and repeated annotations keep their order. |
| `java.sort-annotation-elements` | `false` | bool | Orders the `name = value` pairs of an annotation as its type declares its elements. The declaration is looked up in the file, then in the same source root (the directory the file's package path starts from), then in `java.annotation-elements`, then, with `java.dependency-annotations`, in the project's dependencies. Annotations whose type cannot be resolved, single-value shorthand and lists with a comment inside are left alone. |
| `java.annotation-elements` | `{}` | table | Element orders for annotation types declared outside the source root, keyed by qualified name: `[java.annotation-elements]` then `"jakarta.persistence.Column" = ["name", "unique", "nullable"]`. Nested types are written with `.`. A layer that sets the table replaces the whole table. On the command line or in the environment it is an inline table: `--set 'java.annotation-elements={ "a.B" = ["x", "y"] }'`. |
| `java.dependency-annotations` | `false` | bool | With `java.sort-annotation-elements`, also reads annotation types from the class files of the project's dependencies. The project is the nearest directory above the file with a `pom.xml`, `build.gradle.kts` or `build.gradle`. Its dependencies, transitive ones included, are resolved from those files, version catalogs and the POMs of the local caches, and the jars are read from `~/.m2/repository` and the Gradle cache (`$GRADLE_USER_HOME`, else `~/.gradle`). Nothing is downloaded and no build runs. A jar missing from the caches leaves its annotations alone, so the result can differ between machines whose caches differ. |
| `java.sort-imports` | `true` | bool | Sorts imports into the groups of `java.import-layout`. |
| `java.import-layout` | `["*", "", "javax.*", "java.*", "", "static *"]` | list | Import groups in order. Each entry is a prefix pattern, `static` marks static imports, and `""` separates groups with a blank line. An import goes to the longest matching pattern. |
| `java.remove-unused-imports` | `true` | bool | Removes duplicate imports, and single-type imports whose simple name is not used in the code or mentioned in Javadoc. Wildcard, module and commented imports are always kept. |
| `java.wildcard-imports` | `preserve` | `preserve`, `expand`, `collapse` | `expand` replaces each `import a.b.*` with one single-type import per class of `a.b` that the file names, in its code or in a Javadoc `{@link}`, `@see` or `@throws`; a wildcard the file takes nothing from is dropped. `collapse` replaces the single-type imports of a package with `import a.b.*` once there are `java.wildcard-threshold` of them. Only imports whose meaning provably stays the same change; see [Wildcard imports](#wildcard-imports). Static, module and commented imports, and imports that do not form one block at the top of the file, are never touched. |
| `java.wildcard-threshold` | `5` | 1–999 | How many single-type imports from one package `collapse` needs before it writes a wildcard, like IntelliJ's *Class count to use import with '\*'*. |
| `java.add-braces` | `false` | bool | Wraps the single-statement bodies of `if`, `else`, `for`, `while` and `do` in braces. |
| `java.uppercase-long-suffix` | `true` | bool | Writes `10l` as `10L`. |
| `java.indent-switch-cases` | `true` | bool | Indents `case` labels one level inside `switch`. |
| `java.trailing-commas` | `preserve` | `preserve`, `add`, `remove` | The comma after the last element of an enum constant list, an array initialiser or an annotation element array. `add` ends a list that breaks over several lines with a comma and drops it from a list on one line, and never adds one before an enum's `;`; `remove` drops every trailing comma. A comma with a comment next to it stays, unless it is a block comment at the end of its line. |
| `java.argument-wrapping` | `chop` | `chop`, `fill` | How a list that does not fit on one line wraps: the arguments of a method call, a constructor call or an enum constant, a parameter or record component list, and an `extends`, `implements`, `permits` or `throws` list. `chop` puts one item per line; an argument list first tries all its arguments together on the line after the `(`. `fill` puts as many items on each line as fit, starting right after the `(` and moving the first item down only when it does not fit there. An argument that has to break over several lines gets lines of its own. A list keeps `chop` when it holds a line comment, a comment on its own line or a block comment in front of an item, or an item that always spans lines (a block-bodied lambda, an anonymous class, a switch expression or a text block). A block comment after an item moves to the end of the line, as it does everywhere, and that item ends its line. Annotation arguments always chop. |

### Wildcard imports

Rewriting a wildcard needs the full list of classes in each package involved. It comes from three places:

- **The JDK**: `lib/ct.sym` of the JDK in `JAVA_HOME`, or else of the `java` found on `PATH`, read for that JDK's own release. A package the JDK holds is taken from it alone. Without a JDK nothing changes, because every file sees `java.lang`.
- **The source tree**: the file's source root and, in the Maven and Gradle layout (`src/<set>/java`), the module's other source sets. A file sees its own set and `src/main/java`; a class that only another set declares makes its name undecidable.
- **The project's dependencies**, found as for `java.dependency-annotations`: the nearest `pom.xml`, `build.gradle.kts` or `build.gradle` above the file, and the jars in the local Maven and Gradle caches. From another package, only public classes count.

Imports change only when every name the change could affect still refers to the same class: classes declared in the file come first, then single-type imports, then the file's own package, then the wildcards, `java.lang` and the static wildcards together.

A static wildcard `import static a.B.*` brings in the static member types of `B`: those it declares and those it inherits from its superclass and interfaces, the way `javac` sees them. A member type of an interface counts as static, and an inner class (a nested class without `static`) does not. `B` and its supertypes are read from the source tree, from the dependency jars (the `InnerClasses` attribute of each class file) or from the JDK's `ct.sym`, so a test file with `import static org.junit.Assert.*` has its type wildcards rewritten like any other file.

The imports stay as they are when:

- there is no JDK or no build file, a dependency is missing from the caches, the Gradle build declares dependencies that cannot be read from its text (`project(…)`, `projects.…`, `files(…)`, `fileTree(…)`, `kotlin(…)`, `gradleApi()`, `localGroovy()`), a Java file of the module does not parse, or the module has Kotlin, Groovy or Scala sources
- a name the file uses could come from two wildcards, or from a wildcard and `java.lang`
- the file has an `import static a.B.*` and a name the change affects would reach it, while `B` or one of its supertypes cannot be read, or two of its supertypes bring in different types of that name
- the file has a module import and a name the change affects would reach it, because the packages a module brings in are not listed
- for `collapse`, the new wildcard would offer a name the file uses that the file declares itself, that its own package or `java.lang` holds, that another wildcard supplies, or that nothing imports today

Classes that exist only in generated sources or in ignored directories are not seen, and the JDK's newest release is used even for a project that targets an older one. The result therefore depends on the JDK and the caches of the machine, as with `java.dependency-annotations`: run it where the project builds.

### Statement paragraphs

With `java.paragraphs` on, a blank line goes between adjacent statements of different kinds. The kinds are:

- local declarations
- assertions: `assert` statements and calls whose name starts with `assert` or `verify`, or is `fail`
- local classes, records and interfaces
- everything else

Within a run of declarations, a new paragraph starts at a declaration that reads two or more names bound earlier in the same paragraph. A declaration initialised with `new …` is set apart when the next declaration calls a method on it.

```java
int a = 5;
int b = 5;

int x = a + b;

System.out.println(x);
```

The pass only ever adds blank lines; it never removes or reorders anything. It leaves alone:

- statements already separated by a blank line or a comment
- statements inside a formatter-off region

### Javadoc reflow

With `java.javadoc-reflow` on, every `/**` comment whose lines all start with `*` is laid out again. Only spacing and line breaks change: the words stay the same and in the same order.

- **Prose** is wrapped to `max-width`, measured from the comment's own indentation. A word longer than the line, such as a URL, stands alone on its line.
- **Paragraphs** end at a blank ` *` line. A word that starts with `<p>` (or `<p` with attributes) also starts a new paragraph, and a `<p>` standing alone is joined to the word after it, as the Google style asks. Exactly one blank ` *` line separates two paragraphs, and leading and trailing blank lines go.
- **Block tags** follow one blank ` *` line, with no blank lines between them. A tag's continuation lines are indented four spaces, as google-java-format does. With `java.javadoc-align-tags`, the descriptions of consecutive `@param` tags start in one column, as do those of consecutive `@throws` and `@exception` tags; `@return` and the other tags are followed by a single space. Without it, every tag is.
- **Kept as written**, line by line: everything from an opening `<pre>`, `<table>`, `<ul>`, `<ol>`, `<dl>`, `<blockquote>` or `<h1>`–`<h6>` to its closing tag, a line holding `<li>`, `<dt>`, `<dd>`, `<tr>`, `<td>` or `<th>`, and a `{@code}`, `{@literal}` or `{@snippet}` that spans several lines. A region that is never closed keeps the rest of the comment as written. The text before such a region on its first line, and after it on its last, stays on those lines.
- **Never broken**: a `{@code …}` or `{@literal …}` on one line, spacing included, and the reference of `{@link …}` and the other inline tags, of `@see`, of `@param` and of `@throws`, including the spaces inside its parentheses. With `java.javadoc-split-inline-tags`, the inline tags break like prose, `{@code …}` and `{@literal …}` aside. A word that starts with `@` never begins a line, where Javadoc would read it as a block tag.
- **One-line comments**: `/** Text. */` on a line of its own stays on one line while it fits, and is broken over several lines when it does not, or when it holds more than one paragraph. A comment already on several lines is never joined into one.
- **Left alone**: `/*` comments, `/***` banners, `/**` comments with a line that does not start with `*`, a comment that trails code on its line, a one-line comment that shares its line with code, and Markdown documentation comments (`///`, JEP 467).

## Gradle

| Key | Default | Values | Effect |
| --- | --- | --- | --- |
| `gradle.sort-dependencies` | `false` | bool | Sorts each run of single-line declarations inside `dependencies {}` by configuration, then by coordinate. A blank line or a comment ends a run. |

## Maven

| Key | Default | Values | Effect |
| --- | --- | --- | --- |
| `maven.canonical-order` | `true` | bool | Reorders the children of `<project>` into Maven's recommended order. A comment travels with the element after it. Nothing under `<configuration>` is reordered. |
| `maven.sort-dependencies` | `false` | bool | Sorts `<dependency>` elements within each run by `groupId`, then `artifactId`. It is off by default because classpath order can matter. |

## Presets

A preset sets several keys at once. It applies below the layer that names it, so the same file can still override what the preset sets. `preset = "google"` in a configuration file, `JAVA_FORMATTER_PRESET=google` and `--preset google` are equivalent.

| Preset | Indent | Continuation | Width | Operators | Import layout |
| --- | --- | --- | --- | --- | --- |
| `tecnio` (the defaults, plus `final`) | 4 | 4 | 120 | `start` | others, `javax.*`, `java.*`, then static imports |
| `intellij` | 4 | 8 | 120 | `end` | others, `javax.*`, `java.*`, then static imports |
| `google` | 2 | 4 | 100 | `start` | static imports, then all others |
| `aosp` | 4 | 8 | 100 | `start` | static, `android.*`, `androidx.*`, `com.android.*`, others, `java.*`, `javax.*` |

`tecnio` is the defaults with `java.final-locals`, `java.final-parameters` and `java.final-catch-parameters` turned on, which no other preset does.

`intellij` keeps the layout the formatter had before its defaults changed, which is also what `preset = "default"` names, so a configuration written for those defaults keeps its output. `google` and `aosp` follow google-java-format. They set:

| Key | `tecnio` | `intellij` | `google`, `aosp` |
| --- | --- | --- | --- |
| `java.blank-lines-after-class-header` | `1` | `0` | `0` |
| `java.keep-class-header-gap` | `false` | `false` | `true` |
| `java.keep-bodyless-method-gaps` | `true` | `false` | `false` |
| `java.empty-body` | `split` | `join` | `join` |
| `java.unbraced-body` | `same-line` | `next-line` | `same-line` |
| `java.align-parameters` | `true` | `false` | `false` |
| `java.keep-chain-breaks` | `true` | `false` | `false` |
| `java.space-before-array-initializer` | `false` | `true` | `true` |
| `java.space-empty-for-clauses` | `false` | `false` | `true` |
| `java.local-annotations` | `preserve` | `inline` | `by-arguments` |

Every preset sets `java.sort-annotations` to `none` and `java.argument-wrapping` to `chop`. google-java-format, which `google` and `aosp` follow, puts arguments and parameters all on one line, all on the next line, or one per line, and packs several per line only when every argument is a short literal or name. IntelliJ's own default leaves long lists unwrapped, which neither value reproduces, so `intellij` keeps the formatter's established layout rather than imitating the IDE. `fill` is the layout of Eclipse's built-in profile, "Wrap where necessary".

`google` also turns on `java.javadoc-reflow` and `java.javadoc-split-inline-tags`, and turns off `java.javadoc-align-tags`.

## Regions left as written

Code between `// @formatter:off` and `// @formatter:on`, or between `// java-formatter:off` and `// java-formatter:on`, is printed exactly as written. Both line and block comments work as markers. The region covers each whole declaration or statement it touches.
