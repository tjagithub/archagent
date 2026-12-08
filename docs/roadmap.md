# First slice

## Milestone 1: in-process engine (done)

- Crates: `core` (config, levels, views, findings, delivery), `snapshot` (git CLI), `lang-ts` (oxc, cccc-es), `rules`, `engine`, `cli`.
- Snapshots `base`, `head`, `staged`, `worktree` and any revision, compared with git diff grammar.
- TS extractor: imports, top-level definitions, function complexity.
- Axes `name`, `scope`, `kind`, `value`. Signatures `conflicting-truth`, `duplicate-definition`, `shadowing`, and `[[signature]]` blocks. A signature with an unknown axis is disabled with a notice.
- Layer rules (`may_import`, `deny_packages`) and `complexity` (`max_cognitive`).
- Static `[[view]]` blocks. Delivery with extent, budget, grouping and pages.
- Commands: `check run [RANGE]`, `module list`, `view show <path>`. Exit 1 when an enforced finding is new or worse, exit 2 on usage or config errors.

## Milestone 2: daemon (done)

- Crate `daemon`: JSON-RPC 2.0 over `<common-dir>/archagent/daemon.sock`, one message per line, std threads.
- Methods: `daemon.status`, `daemon.stop`, `check.run`, `module.list`, `view.show`, `worktree.list`, `events.watch` (pushes `event`).
- Worktrees from `git worktree list`, rediscovered when `<common-dir>/worktrees/` changes. Each root is watched recursively.
- A change waits 300 ms for quiescence, then base → worktree is checked again. Subscribers get the findings that appeared and cleared, within the budget.
- One blob-ID cache for all worktrees. An `archagent.toml` change reloads the engine of that worktree.
- The first client starts the daemon; it stops after 30 min idle (`ARCHAGENT_IDLE_SECS`). A client of another build restarts it.
- CLI: `daemon start|stop|status`, `worktree list`, `events watch [--all] [--budget]`, `--no-daemon` / `ARCHAGENT_NO_DAEMON=1`. When the daemon cannot be reached, `check`, `module` and `view` run in-process.

## Milestone 2b: bounded load (done)

- Crate `broker`, worker pool, per-root `Serial` rechecks, subscriber outboxes, `BUSY`, `missed` (ADR 15).
- Daemon lifetime lock and client start lock; no in-process fallback after a start timeout.

## Milestone 3: sessions and views

1. `session register|list|tree`, client identity and parent sessions.
2. Runtime views: `view open|close|tree`, roll-up of closed views.
3. `findings next|ack|defer` and claims on graph scope.
4. Durable outbox: SQLite, sequence numbers, `events watch --since`.
5. Notifications named as documented (`findings.changed`, `view.closed`); the code still sends `event`.
6. gix instead of the git CLI (ADR 6).

## Known gaps

- A complexity finding that crosses its budget is `new` and has no before value. It should show the original metric.
- Imports resolve only relative specifiers. tsconfig `paths` and package `exports` come later.
- No Rust extractor yet.
- The blob-ID cache never evicts entries.
- Recursive watches are cheap with FSEvents. With inotify they cost one watch per directory, including ignored ones.
- Staged changes and new commits do not trigger a recheck; only worktree files do.

# Open questions

- Default budget per message, and the value of *k* for heading warnings.
- Weights for axis similarity, and the overlap threshold.
- Baseline format and where it is stored per branch.
