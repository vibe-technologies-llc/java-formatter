---
name: add-style-option
description: Use when adding or renaming a java-formatter setting (a key in java-formatter.toml, a JAVA_FORMATTER_* variable or a --set key). Covers the schema, Style, presets, the formatter, the verifier, docs, fixtures, profiles and migrations.
---

# Adding a style option

1. **Schema.** Add a `Setting` to `SETTINGS` in `src/config/schema.rs`: a dotted key under the right section, a `Kind` with a tight range or a choice list, and a default that keeps today's output unchanged unless the change is deliberate.
2. **Style.** Add the typed field to `Style`, `JavaStyle`, `GradleStyle` or `MavenStyle` in `src/config/style.rs`, and read it in `Style::from_values`.
3. **Presets.** If the option belongs to a preset's identity, set it in `src/config/presets.rs` for every preset, not just one.
4. **Renames.** When renaming, keep the old key readable as an alias in `src/config/layers.rs` and add a test loading the old spelling; see `.claude/rules/configuration.md`.
5. **Formatter.** Implement the option. If it changes tokens rather than layout, plan it in `src/java/rewrite/` and teach `src/java/verify.rs` the same canonicalisation, or every changed file becomes `UnsafeFormat`.
6. **Docs.** Add a row to `docs/style-options.md`; `tests/docs.rs` fails until you do.
7. **Fixture.** Add `tests/fixtures/java/<area>/<Name>.java` with a `<Name>.java.style.toml` that turns the option on, generate the expected output with the `update-goldens` skill, and read it.
8. **Profiles.** If the option changes layout or tokens, add it to a profile in `tests/support/profiles.rs`. That brings it under the property tests, the `java_format` fuzzer and corpus sweeps.
9. **Check.** Run `cargo xtask check`, then `cargo xtask corpus <a real tree>` for the affected profile, and update the rules file for that area.
