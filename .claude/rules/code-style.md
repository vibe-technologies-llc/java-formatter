# Code style

- No comments in any Rust file, including tests, xtask, fuzz targets and benches. `cargo xtask no-comments` fails on any `//` or `/* */` outside literals, and the PostToolUse hook in `.claude/settings.json` runs it after every edit. Anything a comment would say becomes a name, a type or a function. Design notes go in these rules files or in `docs/`.
- Format with `rust-formatter` (`rust-formatter --check .` in `cargo xtask check`). `rust-formatter.toml` keeps it away from the TOML fixtures.
- Imports are grouped std, then external crates, then `crate`/`super`, with one `use` per crate.
- Statements are grouped into paragraphs by kind: bindings, then the assertions on them.
- Clippy runs at `pedantic = deny`, with the allowances in `Cargo.toml`. `unsafe_code` is forbidden.
- Dependencies carry full three-part versions taken from crates.io when added, with only the features the code uses.
- `rust-version` in `Cargo.toml` is the oldest toolchain that builds the crate, declared for people who build it from source. It is not a constraint on the code: when a change or a dependency needs a newer release, raise it in the same commit. The `minimum-rust` CI job fails when it is out of date.
- The `cli` feature, on by default, holds the binary and everything that needs the filesystem, `git` or threads: `cli`, `runner`, `git`, `indexes`, `config::resolver`, `java::source_tree` and the jar and JDK readers in `dependencies/`. A dependency only those use is `optional` and listed under `cli`. The library without it must build for `wasm32-unknown-unknown` with no `getrandom`, so no `ahash` or `zip` outside the feature.
- Pure-Rust crates only, except libFuzzer in `fuzz/`.
- Locks are `parking_lot`; maps keyed by internal data may use `ahash`.
- TOML is parsed through `error::parse_toml_document`. It validates with the `toml` crate before `toml_edit` sees the text, because `toml_edit` 0.25 panics on some malformed inline tables.
