# Community

## Contribution guides

- [S] **`CONTRIBUTING.md`.** A guide at the repository root that the templates below link to. It covers:
  - building, and the checks a change must pass: `cargo xtask check`, plus `cargo xtask gradle-plugin` for changes under `gradle-plugin/`
  - formatting with `rust-formatter`, never `cargo fmt`, and the no-comments rule that `cargo xtask no-comments` enforces
  - how to turn a formatting bug into a fixture under `tests/fixtures` or `tests/regressions`, and how to regenerate goldens with `UPDATE_EXPECT=1`
  - how a new setting is added (the steps of the `add-style-option` skill, written for people)
  - that the roadmap in `docs/ROADMAP.md` lists open work, and that a change implementing an entry deletes it
  - licensing: contributions are accepted under AGPL-3.0-only

  Most of this already exists in `CLAUDE.md` and `.claude/rules/`, so point to those files rather than copying them, so the two cannot drift apart.

## GitHub templates

- [S] **Issue forms.** YAML forms under `.github/ISSUE_TEMPLATE/`:
  - **`bug.yml`** for wrong or unsafe output. It asks for the output of `java-formatter --version`, a minimal input file, the output of `--print-config` for that file, the error code from `--message-format json` when there is one, and the expected and actual output.
  - **`style-request.yml`** for a new setting or layout rule. It asks for a before-and-after example and which existing style (IntelliJ, Google, AOSP, Eclipse) does it that way.
  - **`gradle-plugin.yml`** for the plugin. It asks for the Gradle and JDK versions and the `javaFormatter { }` block.
  - **`config.yml`**, which turns off blank issues and links to `SECURITY.md` for vulnerabilities.
- [S] **Pull request template.** `.github/pull_request_template.md`: what the change does and why, which roadmap entry it implements (and that the entry is deleted), and a checklist:
  - `cargo xtask check` passes
  - a fixture or regression test covers the change
  - rules and docs are updated in the same commit
  - formatting is still idempotent under every profile

## Policies

- [S] **`SECURITY.md`.** It says which versions are supported (the latest `master`, until releases exist), what counts as a security issue (a crash or hang on crafted input, output that changes what the code means and passes the safety check, writes outside the formatted files), and that reports go through GitHub's private vulnerability reporting, which has to be turned on in the repository settings. No e-mail address or personal contact goes in the file.
- [S] **`CODE_OF_CONDUCT.md`.** Contributor Covenant 2.1, taken verbatim from its published text. The enforcement contact is left for the maintainer to fill in themselves. Never fill it with an address taken from git config or anywhere else.
