# Roadmap

Open work only. The work is split by kind into the files below. Each file keeps `## Category` headings over `- [complexity] Item` bullets.

| File | Holds |
| --- | --- |
| [FEATURES.md](FEATURES.md) | Gaps: settings, rewrites and modes that are not built |
| [TESTING.md](TESTING.md) | Proof and tooling: differentials, sweeps and fuzz coverage still missing |
| [BUGS.md](BUGS.md) | Wrong output or crashes that are known and not yet fixed |
| [COMMUNITY.md](COMMUNITY.md) | Contribution guides, GitHub templates and project policies that are not written |

A file for performance work is created when its first entry arrives.

## Reading an entry

`- [M] text`: the bracket is the complexity. A `blocked: <thing>` after it names what the entry waits on.

| Complexity | Meaning |
| --- | --- |
| `S` | one function or file, with a test beside it |
| `M` | several modules, or a design choice inside one |
| `L` | a new subsystem, a migration, or open-ended work |

## How the files are kept

- The change that implements an entry deletes it, or narrows it to exactly what is left. A category disappears once it is empty.
- The shipped design goes into the `.claude/rules/` file and the `docs/` page covering it, never here.
- Within a category, entries that can start now come first, ordered from most to least important.
