# 5. Worktree-aware index with a blob-ID cache

- Status: accepted
- Date: 2026-12-08

> In the context of agents in many worktrees, facing repeated parsing of mostly identical files, we decided for a blob-ID cache with worktree overlays, and neglected a separate index per worktree, to achieve one parse per blob and cross-worktree queries, accepting the complexity of overlay invalidation.

## Context

Users run agents in many git worktrees. Each worktree differs from the base by a few files.

## Decision

Discover worktrees from git and watch `<common-dir>/worktrees/`. Cache parsed files by git blob ID.
Each worktree graph is an overlay of changed files on the base graph.

## Consequences

- Identical files are parsed once across all worktrees.
- Cross-worktree checks (conflicts, drift, merge order) become graph queries.
