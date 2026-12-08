# First slice

## Milestone 1: in-process engine (done)

- Crates: `core` (config, levels, views, findings, delivery), `snapshot` (git CLI), `lang-ts` (oxc, cccc-es), `rules`, `engine`, `cli`.
- Snapshots `base`, `head`, `staged`, `worktree` and any revision, compared with git diff grammar.
- TS extractor: imports, top-level definitions, function complexity.
- Axes `name`, `scope`, `kind`, `value`. Signatures `conflicting-truth`, `duplicate-definition`, `shadowing`, and `[[signature]]` blocks. A signature with an unknown axis is disabled with a notice.
- Layer rules (`may_import`, `deny_packages`) and `complexity` (`max_cognitive`).
- Static `[[view]]` blocks. Delivery with extent, budget, grouping and pages.
- Commands: `check run [RANGE]`, `module list`, `view show <path>`. Exit 1 when an enforced finding is new or worse, exit 2 on usage or config errors.

## Milestone 2: daemon

1. `daemon start|stop|status`, keyed on the git common dir.
2. Worktree discovery and watching. The blob-ID cache moves into the daemon.
3. Runtime views and sessions; `view tree`, `events watch`, `findings next`.
4. gix instead of the git CLI (ADR 6).

## Known gaps

- A complexity finding that crosses its budget is `new` and has no before value. It should show the original metric.
- Imports resolve only relative specifiers. tsconfig `paths` and package `exports` come later.
- No Rust extractor yet.

# Open questions

- Default budget per message, and the value of *k* for heading warnings.
- Weights for axis similarity, and the overlap threshold.
- Baseline format and where it is stored per branch.
