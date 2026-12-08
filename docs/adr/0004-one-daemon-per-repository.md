# 4. One daemon per repository

- Status: accepted
- Date: 2026-12-08

> In the context of many agents and worktrees in one repository, facing slow re-indexing on every call, we decided for one daemon per git common dir, over JSON-RPC on a Unix socket, and neglected one-shot runs and one daemon per worktree, to achieve a warm, shared graph, accepting daemon lifecycle and version handling, and a separate in-process mode for CI.

## Context

Re-indexing on every call is slow. Many agents and worktrees need one shared view.

## Decision

Run one daemon per repository, keyed on `git rev-parse --git-common-dir`. Clients talk JSON-RPC 2.0 over `<common-dir>/archagent/daemon.sock`.
The first client starts it. It stops when idle. `--no-daemon` runs the engine in-process.

## Consequences

- The graph stays warm and updates incrementally.
- Every worktree finds the same daemon.
- CI never depends on a daemon.
