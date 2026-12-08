# 6. Snapshots and comparisons use git diff grammar

- Status: accepted
- Date: 2026-12-08

> In the context of agents, pre-commit and CI that need different comparisons, facing ad hoc diff modes, we decided for blob-ID snapshots compared with git diff grammar, and neglected a custom range syntax, to achieve familiar ranges, staged checks and commit simulation, accepting a dependency on gix for trees, the index and in-memory merges.

## Context

Agents, pre-commit and CI need different comparisons. Cherry-pick and backport questions need commits applied to other bases.

## Decision

A snapshot is a set of blob IDs: `base`, `head`, `staged`, `worktree` or any ref. Comparisons use `git diff` syntax (`A..B`, `A...B`, `<sha>^!`).
Commits can be reported against their parent or simulated onto another base in memory.

## Consequences

- Pre-commit checks exactly what is staged.
- `vector bisect`, backport checks and merge order use the same engine.
- Trees and the index are read with `gix`.
