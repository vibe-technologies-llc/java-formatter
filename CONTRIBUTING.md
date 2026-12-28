# Contributing

Thanks for helping. This guide covers what a change has to do to be accepted. The design lives in [`CLAUDE.md`](CLAUDE.md) and [`.claude/rules/`](.claude/rules), which this guide points to rather than copies, so they are the source of truth.

By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md). Report vulnerabilities as [SECURITY.md](SECURITY.md) describes, never in a public issue.

## Where to start

- [`docs/ROADMAP.md`](docs/ROADMAP.md) lists the open work. A change that implements an entry deletes it, or narrows it to what is left.
- For anything bigger than a small fix, open an issue first, using one of the forms under [`.github/ISSUE_TEMPLATE/`](.github/ISSUE_TEMPLATE).
- `CLAUDE.md` describes the pipeline and the invariants. Read the rules file for the area you touch: [`.claude/rules/`](.claude/rules) has one per subject, and the table in `CLAUDE.md` says which covers what.

## Building and checking

You need a current stable Rust toolchain (`rust-version` in `Cargo.toml` is the oldest that builds) and a nightly one for `rustfmt`. Install the two tools the checks call:

```sh
cargo install cargo-nextest
cargo install --locked --git https://github.com/vibe-technologies-llc/rust-formatter rust-formatter
```

| Command | Purpose |
| --- | --- |
| `cargo nextest run` | All tests except the javac differential |
| `cargo nextest run --run-ignored only` | The javac differential, which needs `javac` |
| `cargo xtask check` | Tests, doc tests, clippy with `-D warnings`, `rust-formatter --check` and the no-comments check |
| `cargo xtask gradle-plugin` | Builds the Gradle plugin and runs its TestKit tests; needs JDK 17 or newer |
| `cargo xtask maven-plugin` | Builds the Maven plugin and runs its integration tests; needs JDK 17 or newer |

A change must pass `cargo xtask check`. A change under `gradle-plugin/` must also pass `cargo xtask gradle-plugin`, and one under `maven-plugin/` must pass `cargo xtask maven-plugin`. CI runs all three on every pull request.

## Code style

[`.claude/rules/code-style.md`](.claude/rules/code-style.md) is the full list. The two rules that fail a check:

- **Format with `rust-formatter`, never `cargo fmt`.** It drives nightly rustfmt with settings `cargo fmt` does not carry. Run `rust-formatter .`, and `rust-formatter --check .` to verify.
- **No comments in any Rust file**, tests and xtask included. `cargo xtask no-comments` fails on any `//` or `/* */` outside a literal. What a comment would say becomes a name, a type or a function; design notes go in the rules files or `docs/`.

## Turning a formatting bug into a test

1. Reduce the input to the smallest file that shows the problem.
2. Put it under `tests/fixtures/java/<area>/<Name>.java`, or under `tests/fixtures/gradle` or `tests/fixtures/maven` for build files. Java fixtures must be valid, self-contained Java, because the javac differential compiles them. A `<Name>.java.style.toml` next to it sets the style for that fixture.
3. Regenerate the expected output:

   ```sh
   UPDATE_EXPECT=1 cargo nextest run --test golden
   ```

4. Read `git diff -- tests/expected` hunk by hunk. Every change must follow from the fix; anything else is a regression to fix in the code. The [`update-goldens`](.claude/skills/update-goldens/SKILL.md) skill has the full steps.
5. Run `cargo nextest run --test golden` again without the variable. It also checks that the expected output is idempotent.

A crash, an `UnsafeFormat` or non-idempotent output found by fuzzing becomes a file under `tests/regressions/<target>/` or an entry in `CASES` in `tests/regressions.rs` before it is fixed. The [`fuzz-and-triage`](.claude/skills/fuzz-and-triage/SKILL.md) skill describes `cargo xtask fuzz --seconds N`, and the [`corpus-sweep`](.claude/skills/corpus-sweep/SKILL.md) skill describes `cargo xtask corpus <dirs…>`. Run a sweep after a change to the lexer, parser, printer, rewrites or build-file formatters.

## Adding a setting

The [`add-style-option`](.claude/skills/add-style-option/SKILL.md) skill is the checklist; in order:

1. Add a `Setting` to `SETTINGS` in `src/config/schema.rs`, with a tight range or choice list and a default that keeps today's output unchanged unless the change is deliberate.
2. Add the typed field to `Style` (or `JavaStyle`, `GradleStyle`, `MavenStyle`) in `src/config/style.rs` and read it in `Style::from_values`.
3. If it belongs to a preset's identity, set it in `src/config/presets.rs` for every preset.
4. When renaming a key, keep the old one readable as an alias in `src/config/layers.rs` and test the old spelling.
5. Implement it. A change that rewrites tokens rather than layout is planned in `src/java/rewrite/`, and `src/java/verify.rs` must learn the same canonicalisation, or every changed file becomes `UnsafeFormat`.
6. Add a row to `docs/style-options.md`; `tests/docs.rs` fails until you do.
7. Add a fixture with a `.style.toml` that turns the option on, regenerate the goldens as above and read them.
8. If it changes layout or tokens, add it to a profile in `tests/support/profiles.rs`, which brings it under the property tests, the fuzzer and the corpus sweeps.
9. Run `cargo xtask check`, then `cargo xtask corpus <a real tree>`, and update the rules file for the area.

A stored-format change, such as a config key, needs a migration. Existing config files must keep loading; see [`.claude/rules/configuration.md`](.claude/rules/configuration.md).

## Submitting

- Update the rules in `.claude/rules/` and the docs under `docs/` in the same commit as the change that makes them false.
- Keep the change to one subject, and describe it in the pull request template. The template asks which roadmap entry it implements, and the entry is deleted in the same change.
- The pull request template's checklist is the bar for review.

## License

The project is licensed under AGPL-3.0-only, see [LICENSE](LICENSE). A contribution is accepted under the same license: by opening a pull request you state that you have the right to submit the work and that it is released as AGPL-3.0-only.
