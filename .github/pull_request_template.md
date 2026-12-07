## What and why

## Roadmap entry

Implements the entry `...` in `docs/ROADMAP.md` or the file it indexes, and the entry is deleted in this change. Write "none" when the change is not on the roadmap.

## Checklist

- [ ] `cargo xtask check` passes
- [ ] `cargo xtask gradle-plugin` passes, for a change under `gradle-plugin/`
- [ ] `cargo xtask maven-plugin` passes, for a change under `maven-plugin/`
- [ ] A fixture or regression test covers the change
- [ ] The rules in `.claude/rules/` and the docs are updated in the same commit
- [ ] Formatting is still idempotent under every profile
