# Milestone 2: daemon

Status: done

- Crate `daemon`: JSON-RPC 2.0 over `<common-dir>/archagent/daemon.sock`, one message per line, std threads.
- Methods: `daemon.status`, `daemon.stop`, `check.run`, `module.list`, `view.show`, `worktree.list`, `events.watch` (pushes `event`).
- Worktrees from `git worktree list`, rediscovered when `<common-dir>/worktrees/` changes. Each root is watched recursively.
- A change waits 300 ms for quiescence, then base → worktree is checked again. Subscribers get the findings that appeared and cleared, within the budget.
- One blob-ID cache for all worktrees. An `archagent.toml` change reloads the engine of that worktree.
- The first client starts the daemon; it stops after 30 min idle (`ARCHAGENT_IDLE_SECS`). A client of another build restarts it.
- CLI: `daemon start|stop|status`, `worktree list`, `events watch [--all] [--budget]`, `--no-daemon` / `ARCHAGENT_NO_DAEMON=1`. When the daemon cannot be reached, `check`, `module` and `view` run in-process.
