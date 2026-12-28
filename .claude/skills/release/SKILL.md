---
name: release
description: Use to publish a java-formatter release on GitHub and move master to the next version, or when a release run fails.
---

# Release

`master` carries the version of the next release. A release is a `v<version>` tag on a commit of `master` whose CI passed, and the version is bumped right after it. `X` is the version in `Cargo.toml`, `Y` the one after it: the next minor, unless the user names another.

1. **Check the commit.** `git fetch`, be level with `origin/master`, with a clean tree. The CI run for exactly that commit must have succeeded: `gh run list -w CI -c "$(git rev-parse HEAD)"`. Do not push while it runs, because a push cancels it. After a formatter change, the `corpus-sweep` skill should be clean too.
2. **Tag and push the tag.**

   ```sh
   git tag -a vX -m "java-formatter X" <commit> && git push origin vX
   ```

   `.github/workflows/release.yml` checks that the tag names the version in `Cargo.toml`, creates the release with `SHA256SUMS` once the Linux and Windows builds pass, and attaches the macOS binaries when those finish.
3. **Wait for the `GitHub release` job, not for macOS**, whose runners can queue for hours; the steps below do not need it. `gh release view vX` then lists one archive per Linux and Windows target, plus `SHA256SUMS`. Download the archive for this machine, verify its checksum and run `java-formatter --version`.
4. **Write the notes.** The generated ones only list pull requests. Summarise `git log <previous tag>..vX` for users, with changed output and new settings first, and set it with `gh release edit vX --notes-file <file>`. Name anything that changes the output of an existing configuration.
5. **Move `master` on.** `cargo xtask bump Y` writes the version everywhere: manifests, lock files, both plugins, the PKGBUILD and the docs. Run `cargo xtask check`, commit as `Start Y` and push. A new file that names the version joins `PLACES` in `xtask/src/bump.rs`.

## When the run fails

Nothing is published until every Linux and Windows target has built, and a macOS failure leaves the release up without its binaries. For a runner problem, `gh run rerun <id> --failed`. For a problem in the code or the workflow, fix it on `master`, wait for CI, then delete the tag (`git push origin :vX && git tag -d vX`) and tag the fixed commit. Once the release exists, never move its tag: fix forward with a patch version.
