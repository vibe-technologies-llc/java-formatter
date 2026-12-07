# Security policy

## Supported versions

There are no releases yet. The latest commit on `master` is the only supported version, and fixes land there.

## What counts as a security issue

- A crash or hang on crafted input. The library never panics, and a file that takes unbounded time or memory is a denial of service for anyone who runs the formatter on code they did not write.
- Output that changes what the code means yet passes the safety check. The check is meant to catch every such case, so one that slips through is a security issue as well as a correctness bug.
- A write outside the files being formatted, whether by following a path out of the tree, overwriting something other than the formatted file, or leaving a half-written file behind.

Wrong layout, unstable output and a file reported as `unsafe-format` are ordinary bugs, and belong in the [issue tracker](https://github.com/vibe-technologies-llc/java-formatter/issues/new/choose).

## Reporting a vulnerability

Report it through GitHub's private vulnerability reporting: [open a private report](https://github.com/vibe-technologies-llc/java-formatter/security/advisories/new). Please do not open a public issue or pull request for it.

Include the input that triggers the problem, the output of `java-formatter --version`, and the command line or configuration that was used. A report is acknowledged, assessed, and answered with the outcome. Fixes are published together with an advisory.
