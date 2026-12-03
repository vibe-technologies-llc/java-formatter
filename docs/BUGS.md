# Bugs

## Layout

- [S] **A sole array argument of an annotation does not hug its parentheses.** `@Target({ElementType.TYPE_USE, …})` that does not fit breaks as `@Target(` with the `{` on a line of its own and the elements indented a further level, instead of `@Target({` with the elements one level in and `})` closing together, as a sole block-like call argument does.
