# Bugs

## CLI

- [S] **`--stdin` output loses control characters when standard output is not a terminal.** `runner::run` wraps standard output in an `anstream::AutoStream`, which strips ANSI escape sequences and C0 control characters unless colour is forced, and `stdin` writes the formatted file through it. A string literal or comment holding `\x1b[31m` or `\x04` comes back without it, so an editor piping a file through `--stdin` silently changes it; `--color always` keeps the bytes. The formatted source should go to the raw stream, with only reports and diffs going through `AutoStream`, and a test should pipe a file with control characters through `--stdin`.
