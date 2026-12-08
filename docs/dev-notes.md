# Development notes

A dated log of what was built and learned. Decisions go to `docs/adr/README.md`; gaps go to `docs/roadmap.md`.

## 2026-12-08: milestone 1, in-process engine (`feat/first-slice`, ae90972)

- oxc 0.160 (the version cccc-es 1.10.2 uses). `Statement` inherits `Declaration` and `ModuleDeclaration` variants:
  use `as_declaration()` / `as_module_declaration()`. `export const` is `ExportDeclaration`; re-exports with a source
  are `ExportFromDeclaration` and `ExportAllDeclaration`. `BindingPattern::BindingIdentifier` holds simple names.
- `cccc_es::analyze_source(path, src)` gives nested `FunctionReport`s; `cccc_core::report::for_each_function` flattens them.
- Overlap needs visibility: two definitions overlap only in one file, or when one file imports the other and the
  definition is exported. Without that rule, every `LIMIT` in unrelated files was flagged.
- Snapshot of `worktree`: `git ls-files -z --cached --others --exclude-standard`, read from disk, blob ID = SHA-1 of
  `blob {len}\\0{content}`, so worktree and tree blobs share one cache key.

## 2026-12-08: milestone 2, daemon (`feat/daemon`, 2612c83)

- notify 9: `recommended_watcher(std::sync::mpsc::Sender)` works directly; import `notify::Watcher` for `watch()`.
- macOS FSEvents reports canonical paths (`/private/var/...` for `/var/...`). Canonicalize worktree roots and the
  common dir on both client and server, or the socket paths and the event routing do not match.
- `git rev-parse --show-toplevel` fails inside `.git`; run `git worktree list` with the common dir as cwd instead.
- Socket paths are limited to about 104 bytes on macOS; long ones move to `$TMPDIR`.
- `events.watch`: write the reply before registering the subscriber. An event written first is not a valid
  `Response` (no `id`) and the client skips it, so it is lost.
- Mismatch to fix in milestone 3: the docs name the pushed methods `findings.changed` and `view.closed`;
  the code sends `event`.

## 2026-12-08: load review of the milestone 2 daemon

- `check.run` runs on each connection's thread (`server.rs:76`): concurrent checks are unbounded.
- All rechecks run on the one debounce thread (`watch.rs:83`); a slow worktree delays the others. The fs event channel is unbounded.
- `broadcast` writes to every subscriber while it holds the subscribers lock, 1 s timeout each (`state.rs:213`).
- The startup check thread and the debounce thread can recheck one worktree at once; the older result can win.
- Message volume is small (debounced, budget 3). The load is the checks, not the messages.

## 2026-12-08: a load test crashed the host

- I ran 60 concurrent `check run` clients, 3 watchers and a 200-file rewrite. macOS crashed and rebooted.
- Likely cause: `Client::ensure` has no start lock, so many clients spawn `daemon run` at once. `serve` deletes
  the socket when a connect fails, which also happens when a busy daemon's backlog is full. Orphan daemons keep
  running, each with one worker per core. Clients that time out run the engine in-process as well.
- Needed: a lifetime lock file for the daemon, a start lock in the client, no socket removal while the lock is held,
  and no in-process fallback on start timeouts.
- Rule: no load tests on the dev machine without asking first; test concurrency in the broker unit tests.
- Logs confirmed it: 1,623 distinct `archagent` pids started between 21:18:18 and 21:18:34, against about 64 intended.
  WindowServer logged `Cursor disabled: failed set_cursor_surface` at 21:18:18. The log stops at 21:19:57, and the
  power button forced a reset at 21:21:32 (`btn_rst`). The display driver died under the launch storm, with a game
  holding 7.9 GB. Each unsigned debug binary launch also costs an AMFI and provenance check.
- Fixed: `serve` takes `<common>/archagent/daemon.lock` with `File::try_lock` and alone owns the socket.
  `Client::ensure` takes `start.lock` before it spawns or replaces a daemon. The CLI no longer runs in-process after
  `StartTimeout`. Checked with a sequential smoke test (two checks, one daemon; a direct `daemon run` refused).

## 2026-12-08: running limit from headroom

- The pool size is now a ceiling. A `Gate` (semaphore with a changeable limit) admits workers; `headroom::control`
  sets it every 2 s from the load average and free memory. Live: load 5.4 on 10 cores, 46% free, so limit 5.
- Idle workers hold a permit only for 250 ms (`RECHECK`), so a lowered limit takes effect within that time.
- Surprise: `Status { a: lock(&m).x, b: lock(&m).y }` deadlocks. The first guard lives to the end of the statement.
  Copy the value out first. Found with `sample <pid>` on the hung test binary.
- An old daemon whose status does not parse is now treated as another build and replaced.

## Tooling gotchas

- jouet hooks deny `git add .` and `git add -A` (name the paths), `git stash`, and piping build output to
  `head`/`tail`/`rg`. Commit with `jouet commit <paths> --message`.
- In the REPL, do not name a variable `log`: it shadows the logging helper.
