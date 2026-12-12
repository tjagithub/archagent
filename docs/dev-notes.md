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

## 2026-12-08: archunit for our own architecture

- Added `archunit = "0.0.4"` as a dev-dependency of the CLI crate (0.0.6 is out; 0.0.4 was asked for).
  `crates/cli/tests/architecture.rs` checks the whole workspace; paths are relative to the workspace root.
- The cycle rule found real cycles in the daemon: `state` imported `server::Options` and `watch::Changes`,
  and `outbox`/`watch`/`headroom` imported `state::lock`. Fixed: `Options` in `options.rs`, `Changes` in
  `state.rs`, `lock` in `lib.rs`.
- Crate roots are excepted: `lib.rs` calls its modules while they use its types, which archunit counts as a cycle.
- Gotcha: archunit globs have no `{a,b}` alternation; chain `.except(...)` instead. A target pattern that
  matches nothing passes silently (only subjects have the empty check).
- Cross-crate edges need no rule: Cargo already rejects imports of crates that are not dependencies.

## 2026-12-08: milestone 3, sessions

- New crate `store` (redb): `<common>/archagent/store.redb`. Only the daemon opens it; redb locks the file.
- First built on rusqlite with bundled SQLite, then replaced the same day after review: the data is key-value, and
  SQLite meant a C library (ADR 3). redb also has one writer, but reads never wait for it, so the daemon's
  `Mutex<Store>` went away. Sessions are JSON values keyed by ID; a `clients` table maps client keys to IDs.
- Nested IDs make "descendants of 1" the keys starting `1.`, so `end` needs no recursive query.
- Surprise: redb's file lock is held per `Database`, and threads keep `Arc<State>` after `serve` returns, so a
  second daemon in the same process could not open the store. `serve` now calls `Store::close()` on stop.
- `session.register|end|list` in the daemon (`daemon/src/sessions.rs`); `archagent session register|end|list|tree`.
  `ARCHAGENT_SESSION` is the default parent and the default ID to end.
- Helpers `rpc_error`, `params` and `ok` moved to `daemon/src/rpc.rs`, so new method modules do not import the
  server (the archunit cycle rule would catch that).
- `cli/src/main.rs` was at 290 lines; the clap grammar moved to `cli/src/args.rs`.
- Doc mismatch fixed: the deployment view called the store a cache that can be deleted. Sessions are not a cache.
- `last_seen` changes only on register so far. Requests will carry a session ID once views and acks need it.
- Smoke test: register, a subagent through `ARCHAGENT_SESSION`, a client key, tree, end; one daemon, stopped after.

## 2026-12-08: what pueue's daemon teaches

Read `Nukesor/pueue@main` (0abe603, clone in lib-docs). Ideas worth taking, none adopted yet:
- `add` saves and returns the task ID at once; the client waits separately (`pueue wait` polls).
- On restore, states that cannot survive a crash are repaired: Running becomes Done(Killed), and groups with
  queued tasks start paused, so nothing runs by surprise.
- Timestamps live inside the status variants (`Stashed { enqueue_at }`); a tick moves due tasks to Queued.
- Groups have their own `parallel_tasks` slots; the next task is by priority, then ID.
- Not to copy: one `Mutex` over all state, a 300 ms polling loop, and saving the whole state under that lock.

## 2026-12-08: what jouet already does (Rust, 0.0.5, source in the cargo registry)

- Session identity from the environment: `JOUET_SESSION_ID`, else `CLAUDE_CODE_SESSION_ID` or `CODEX_THREAD_ID`.
  Liveness from `CLAUDE_PID` plus the process start time, so a reused PID does not count. Both are set in our shells.
- `jouet claim` (`jouet-git` `claim.rs`): advisory path claims, one JSON file per session and pattern under
  `<state>/claims/<sha of git common dir>/`. Standing: live, expired, worktree gone, session gone. No daemon.
- `jouet job` (`jouet-wait` `job.rs`): detached process, a JSON file, and an exit-status file written by `sh`.
- `jouet wait`: first check at once, interval x1.5 per unchanged check up to 15 s, reset on change, last check
  at the deadline.
- Overlap with our plans: claims and sessions. Our claims are on graph scope, jouet's on paths.

## 2026-12-08: other jdx tools worth borrowing from

- pitchfork: a supervisor that ties a daemon's lifetime to the client PIDs using it, with a stop delay. It needs
  the daemon in the foreground.
- usage: `clap_usage` (v5) exports a spec from a clap `Command`; `usage` then makes completions, docs, man
  pages and `usage mcp` for agents. `spec_with_report` says whether the export lost anything.
- mr-boxington (mbx): no daemon; a machine-wide permit pool in the cache dir, released by the kernel when a
  process dies, plus in-flight dedup. Layered TOML config that rejects unknown keys. Byte-budget GC.
- tak: results as JSON lines in `refs/notes/tak`, merged with `cat_sort_uniq`; no database. Gates only on a
  deterministic signal; `--accept BENCH` or a `Tak-Accept:` trailer accepts an intended regression.

## 2026-12-08: milestone 3, agent identity and liveness

- `archagent_daemon::agent`: the caller's identity from the harness environment, and process start times
  (`/proc/<pid>/stat` on Linux, one batched `ps -o pid=,stat=,lstart=` elsewhere; zombies count as gone).
- The CLI registers the agent on each call that connects; the store answers an unchanged register with a read
  and rewrites `last_seen` at most once a minute, so this costs one redb read per call.
- The daemon's `liveness::reap` thread ends sessions of exited processes (`end_reason: process_exited`);
  the idle stop waits while any agent is live, then uses `linger` (60 s).
- Surprise: the archunit cycle check caught `liveness` <-> `state` at once. The `Agents` counter moved to
  `agent.rs`.
- Smoke test: with this shell's `CLAUDE_PID`, `module list` and `worktree list` gave one session
  `claude:<id>` with the PID and start time; the second call reused it.

## 2026-12-08: Rust adapter, and archagent checks itself

- Done first, before the permit pool: the user noted that a tool meant to scope checks cannot check its own
  Rust code. I had also run the full suite after each edit; now affected crates while editing, all at commit.
- syn 3 matches cccc-rs. Facts: items, `use` trees (aliases kept), and two-segment paths such as
  `crate::lock` or `helpers::x`. Upper-case first segments (`Self::`, `Summary::new`) are types in scope.
- Resolution walks `a.rs` / `a/mod.rs` from the crate root. Tests, examples, benches and `src/bin` files are
  their own roots. Workspace crate names come from each `Cargo.toml`, now a snapshot "source" file.
- The graph keeps one edge per target per file; Rust names one module in many paths.
- First run on the repo: 16 findings, 2.2 s cold without the daemon. 11 were `shadowing` between a type and a
  function (`Summary` / `summary`): normal in Rust. The name axis now compares Rust names exactly.
  2 were layer findings in `rules/src/tests.rs` (dev-dependencies): a `tests` view turns layers off there.
- Left: 3 complexity warnings (`server.rs` `connection` 22, `signatures.rs` `check` 22, `layers.rs` `check` 18).
- Probe: a `crate::server` reference added to `protocol.rs` failed `check run` with exit 1, as it should.
- archunit found a cycle I added (`graph` <-> `rust_paths` over `Target`); archagent has no cycle rule yet.
  `Target` moved to the crate root.

## 2026-12-08: cycle rule

- `cycles` in `rules`: Tarjan without recursion, then a breadth-first search for the shortest loop through the
  group's first path. The workspace has no cycles. A probe edge `rust_paths` -> `graph` failed `check run`.
- Parent edges: `graph.rs` uses `crate::Target` and `lib.rs` calls `graph`; that is normal Rust, so a module
  that uses an ancestor (crate root, `mod.rs`, `a.rs` for `a/`) adds no cycle edge.
- Adapter bug found by the test: `use child::Y` beside `mod child;` resolved to a package `child`. Use paths
  that start with a local module now get `self::`, as code paths did.
- The self-check flagged my first Tarjan loop (cognitive 22); it is now a small struct with methods.
- The commit split: the archunit tests alone failed on 6 daemon cycles that the sessions work removed, so
  archunit went into that commit. `jouet commit` counted it as passing only because `main` fails the same way.

## 2026-12-08: machine-wide permits

- One daemon per repository meant N repositories could run N × cores checks. Checks now take a permit from
  `broker::Permits`: `File::try_lock` on `slot-<n>` files in a per-user cache directory (std only, Rust 1.89+).
- From mbx: lease files freed by the kernel, polling with backoff (mbx measured that watching did not pay), and a
  failure degrades to no permit. I left out mbx's registrar lock; each try is one non-blocking lock per slot.
- The permit is taken after the engine opens, around the check alone, so a waiting check holds no snapshot work.
- `held()` probes each slot with `try_lock`, so it briefly takes free slots; fine for `daemon status`.

## 2026-12-09: baselines in git notes, and accepts

- After tak: findings per commit in `refs/notes/archagent`, `cat_sort_uniq` merges, fetch into a scratch ref,
  push without force and retry. This answers the roadmap's open baseline question (ADR 16).
- A set is reused only for the same tool and policy hash. A debug build's tool ID has the binary's mtime, so every
  rebuild ignores old sets; release builds share them by version.
- Accepts stay out of notes, as in tak: a reviewer sees flags and trailers, not notes. The trailer is honoured only
  when the base's config allows it; the test commits the opt-in in the change itself and expects a failure.
- `git log --format=%(trailers:key=...,valueonly)` reads trailers without a parser of our own.
- `check` keeps evaluating both sides with the worktree policy; the recorded set is only a cache of the base side.

## 2026-12-09: usage spec

- `clap_usage` 5.0.0 is a 10-line wrapper over `usage-lib`. Even without default features `usage-lib` needs
  `xx` (duct, nix, rand, windows crates): 46 new crates. So it is a dev-dependency, and the binary embeds the
  committed spec; the test fails when the spec is stale.
- `usage-lib`'s clap conversion drops `env`, so `session end <ID>` looked required. The test copies `env` over.
- The test also needs an `effect` for every visible leaf command, so a new verb must say whether it writes.
- The REPL shell capture trims the final newline; compare outputs with `cmp`, not string equality.

## 2026-12-09: self-check clean

- Split the 3 functions over the complexity budget: `server::connection` (message, subscribe), `layers::check`
  (violation) and `signatures::check` (buckets). The self-check now reports 0 findings.

## 2026-12-09: runtime views

- `view open|close|tree` and `check run --view` (milestone 3 step 2). Merge and apply: `core::runtime`;
  storage: `store::views`; methods: `daemon::views`. `Engine::run` takes a `Request` and an optional view.
- The archunit cycle test caught `server ↔ views` and `sessions ↔ views`. Shared helpers (`engine_for`,
  `worktree`, `store_error`) moved to `daemon::rpc`.
- Doc mismatch: views.md promised roll-ups "by signature and vector change". The roll-up counts new or worse
  findings per module (signatures are modules here); vectors do not exist yet.
- A raise cannot create findings for an `off` module, because rules skip it before views apply.
- `compare` returns findings in key order, so tests must not assume input order.

## 2026-12-09: findings next, ack, defer

- Marks live in the redb `marks` table, keyed `<recipient>\u{1f}<finding key>`, so one range scan reads a
  recipient. `core::inbox` decides what is pending; `daemon::findings` runs `next` in the pool.
- `Engine::prepare` returns the report with its extent and budget, so `next` can filter before it pages.
- An ack before delivery has no fingerprint; the next `next` fills it from the current finding.
- `args.rs` neared 300 lines; the `view` and `findings` verbs moved to `cli/src/verbs.rs`.
- Marks are never pruned; a closed view or ended session keeps them.

## 2026-12-09: claims on layers and globs

- The user chose layers and path globs for claims until bounded contexts exist (decision log).
- `core::claims` resolves a scope with the same globset matching as layers, so `layer:domain` and its paths agree.
- `claim.acquire` runs in the pool: it takes a worktree snapshot to list files. Other claims are resolved
  on this worktree's files too, even when they were made in another worktree.
- Claim IDs are `c<n>` in one store per repository. Claims of ended sessions stay in the table.
- The user raised a semantic engine for overlap and contexts. Today the facts are tree-sitter imports and defs.

## 2026-12-09: field test on zod (monorepo, three worktrees)

zod at 9758cb6: 518 TS files, 9 packages; v4 `core`, `classic`, `mini`, `locales` as layers, other packages may import nothing.

- Speed: a cold `--no-daemon` check took 1.55 s and 40 MB peak. The daemon with three worktrees held 96 MB.
  A warm daemon check took 1.4 s. That was a debug build before gix; see the 2026-12-10 hotpath entry for release times.
- Worktrees: isolated. A bad import in one worktree showed there 1.7 s after the edit; the others stayed at 0 new.
- Cross-package imports: about 280 bare imports (`zod/v4`, `zod/v4/core`) resolve to nothing, so they give no
  layer, cycle or claim edges. Only relative `../zod/src/...` imports gave findings (3).
- Real findings: a 79-file import cycle in v4 core, an 8-file cycle in v3, core importing locales.
- Cycle keys use the group's first file. A cycle that grew from 79 to 83 files was reported as 1 resolved and
  1 new, not as worsened.
- Memory, measured: the binary alone has a 2.9 MB footprint; one cold check of zod (1 MB of TS) peaks at 24 MB.
  The daemon after three worktree checks has a 65 MB footprint, but only 2.5 MB of it is live heap. 49 MB is
  freed memory that macOS malloc keeps (96% fragmentation). Every check also reads the full text of both
  snapshots, even when every blob's facts are cached.
- Heap profile (dhat, `--features dhat-heap`): 13 MB live at peak, 149 MB allocated in total over one check.
  7 MB of the peak is snapshot text: 526 files, 3.5 MB, held twice (base and worktree, the same blobs here)
  for the whole check. About 4 MB is the oxc arena of the file being parsed. The facts are about 1 MB.
  A fresh oxc arena per file causes most of the 149 MB of churn; `cat-file --batch` output is read into one
  growing buffer before it is split. JSON output does not change the peak (24 MB with 0 or 466 KB of JSON).
- Noise: 376 `shadowing` findings, mostly the TS `type X` plus `const X` pair and names that differ only in case
  (`KeyOf` and `keyof`). A new import puts two files in one scope, so one import added two such findings.

## 2026-12-09: snapshots without text, one parse arena per thread

- A snapshot now holds paths and blob IDs only. `Repo::contents` streams the text of cache misses one file at a
  time (one `cat-file --batch` with one reused buffer, or a worktree read), and the text is dropped after its parse.
  A worktree file is hashed again when read, so a file edited mid-check is cached under its new blob, never the old.
- lang-ts parses in a thread-local oxc arena, reset after each file and freed before cccc parses.
- zod at 9758cb6, same config, before and after (debug builds): dhat peak 13.6 MB to 6.6 MB, total allocated
  156 MB to 101 MB. `--no-daemon` check: footprint 25.3 MB to 13.5 MB, 1.44 s to 0.89 s. Daemon after one check
  in each of three worktrees: 84 MB to 35 MB. Findings were the same (539 groups, `--extent global` JSON equal).
- `cccc_es::analyze_source` parses each file a second time in its own new arena. It has no entry point that takes
  a parsed program, so that churn stays until cccc-es gets one.

## 2026-12-09: daemon memory after checks

- The daemon's footprint is a high-water mark, not a leak: 27 to 28 MB over 12 checks of three zod worktrees and
  one edit, with 4.4 MB live. macOS malloc keeps the fragmented Malloc Small regions (85% fragmentation).
- `malloc_zone_pressure_relief(NULL, 0)` frees 0 bytes on this macOS (Darwin 27), so it does not help here.
  The daemon still calls it, or glibc `malloc_trim(0)`, from the headroom loop once the pool is idle after new
  work (`Pool::completed`). The Linux effect is not measured.
- mimalloc was tried as the global allocator and dropped: 41 MB by default, 28 to 32 MB with
  `MIMALLOC_PURGE_DELAY=0`. Its pages show in `footprint` as `IOAccelerator`.
- lang-ts drops a thread's parse arena when one file grew it past 1 MB, so no pool worker keeps a big arena.
- `pgrep -f 'archagent daemon run'` misses a daemon started as `archagent -C <dir> daemon run`; anchor on the path.

## 2026-12-09: lean check JSON

- `--json` prints compact JSON unless stdout is a terminal. A delivered group now serializes each item flat
  (no `finding` wrapper) and leaves out what the group already says: module, status, and level and fix when every
  item matches. `before` is left out when it equals the metric value; an explicit `null` means no earlier value.
  The custom serde is in `core/src/wire.rs` and round-trips, so the daemon protocol uses the same form.
- zod, `--extent global` (522 findings): 477 KB pretty, 309 KB compact, 216 KB lean. Daemon and `--no-daemon`
  output are byte-equal.

## 2026-12-09: workspace package imports

- `package.json` is now a lang-ts source: it gives the package name and each export subpath with its targets in
  condition order (serde_json `preserve_order`). A bare import that names a workspace package tries those targets
  (with `*` patterns and the `.js` → `.ts` twin), then `<dir>/<subpath>`. Unmatched names stay packages.
- Taking the first target that exists in the snapshot picks source over build output without knowing conditions:
  zod's `@zod/source` leads to `src/…`, and `import`/`require` lead to untracked `dist` files.
- zod, same config: layer findings 4 → 25. The new ones are real under that config (bench and resolution import
  zod core, v3, mini and locales). No new cycles. The archunit test caught a graph ↔ packages cycle in the first
  cut, so the specifier helpers moved to `rules/src/specifier.rs`.

## 2026-12-09: stable cycle keys

- A cycle's key is now `cycles:<common directory of its members>`; when two cycles share one, the first file is
  appended. The finding's path is still the first file.
- zod: the cycles are `cycles:packages/zod/src/v4` (79 files) and `cycles:packages/zod/src/v3` (8). Adding
  `core/aa.ts` to the v4 cycle now reads as worsened, 79 → 80; before it was 1 resolved and 1 new.
- Keys changed format, so cycles accepted under the old key show once as new.

## 2026-12-09: less shadowing noise

- zod had 376 shadowing findings, none real: 277 were TS companions (`type X` + `const X`), the rest case-only
  pairs (`ParsedArgs`/`parsedArgs`) or `regexes.email` next to `email()`.
- New axes: `exact-name`, `namespace` (type, value or both) and `visible-name` (same file, or imported by its own
  name). Imports now carry the names they bind; `import * as ns`, renames and `export … from` bind none,
  `export *` binds all. `shadowing` now needs all three plus a different kind.
- zod: shadowing 376 → 0. The case that still fires is a local definition hiding an `export *` name.
- At top level TS rejects a name that is both imported and declared, so `visible-name` mostly matters for Rust
  globs and `export *`. Rust imports carry no names yet and count as binding all.

## 2026-12-09: milestone 3 step 4, event log

- The store logs each pushed event under a sequence number (`events` table, newest 1024 kept). Events carry
  `seq`; `events watch --since N` replays the log after N, then goes on live.
- One lock covers append + queue and replay + subscribe. Without it an event appended during a replay is sent
  twice, or two publishers queue out of order.
- Replays need a budget but the log has no policy, so a logged event is already cut to the config budget.
- 1027 appends to a file store take about 10 s in a test (one fsync each). Fine for events, which come per recheck.
- `state.rs` passed 300 lines; `status()` moved to `state/status.rs`.

## 2026-12-09: milestone 3 step 5, notification names

- Pushed methods are now `findings.changed` and `view.closed`, as the docs said; the old `event` method is gone.
  `Notice` is a serde enum tagged `method`/`params`, so the log and the wire use the same shape.
- `view.closed` carries the closed view with its roll-up, for `view close` and for views closed with their session.
- Clients skip unknown methods, so a newer daemon can add notices. Log entries from the step 4 build (bare events)
  no longer parse and are skipped in a replay.
- The archunit test caught render ↔ views when `render` reused `views::rollup`; `rollup` moved to `render.rs`.

## 2026-12-09: milestone 3 step 6, gix

- `snapshot` reads through gix 0.91: `rev_parse_single`, `merge_base`, tree traversal, the index, a dirwalk for
  untracked files (`.gitignore`, `info/exclude` and `core.excludesFile` apply), `find_blob` in place of
  `cat-file --batch`, `worktrees_including_main`, and commit trailers. `cli.rs` keeps `git` for notes writes,
  notes merge, fetch and push.
- gix with default features pulls in networking, blame and archives; `sha1`, `revision` and `dirwalk` are enough.
- `git rev-parse --show-toplevel` resolves symlinks, so the gix root and common dir are canonicalized to match.
  `~/disk` is a symlink to `/Volumes/disk`, and tempdirs live under `/private/var`.
- Notes trees fan out (`ab/cdef…`) as they grow; `note()` tries depths 0 to 3.
- Two differences from the CLI: a gitlink (submodule) in the index is no longer a staged file, and a dirwalk
  error is an error, where `ls-files` skipped what it could not read.
- `crates/snapshot/tests/gix.rs` compares each read with the git CLI on a temp repo.
- Branches: `main` now holds milestones 1 to 3 step 5; the old stack is kept as labels (`feat/daemon`,
  `feat/sessions`, `feat/zod-fixes`, `feat/events`). Each roadmap step gets its own branch from here on.

## 2026-12-10: tsconfig paths, baseUrl and `#` imports

- lang-ts reads `tsconfig*.json` and `jsconfig.json` as sources: a small stripper turns JSONC into JSON (comments,
  trailing commas), then `extends`, `baseUrl` and `paths` go into `FileFacts.tsconfig`. `package.json` also gives
  its `imports` map.
- `rules/src/aliases.rs` resolves a bare specifier through the nearest config with its `extends` chain: the first
  `baseUrl` and the first `paths` win, child before parent. `paths` targets are relative to `baseUrl` if set, else
  to the config that holds `paths` (TS 4.1 and later). An exact key beats a `*` key; then the longest prefix wins.
- Field test on zod: only `packages/docs` uses aliases (`@/*` with no `baseUrl`, 26 files). A component that
  imported `@/app/layout.config` gave a new layer finding; before, the import resolved to nothing.
- Gaps: a file is not matched to the config that `include`s it; package `extends` and `references` are not read.

## 2026-12-10: profile with hotpath

- hotpath 0.33.3 (https://hotpath.rs) times the functions marked `#[hotpath::measure]`, behind the cli feature `hotpath`.
  With the feature off only `hotpath` and `hotpath-macros` are built, and the macros expand to nothing.
- Run: `HOTPATH_METRICS_SERVER_OFF=true HOTPATH_OUTPUT_PATH=<file> HOTPATH_REPORT=functions-timing archagent …`. Without
  these it serves metrics on localhost:6770 and prints the report to stdout, after the `--json` output.
- The daemon writes its report when it stops. Run `daemon run` with its own output path, as the client writes one too.
- zod at 9758cb6, wall time without the profiler: cold 0.84 s debug, 0.08 s release; warm daemon 0.19 s debug,
  0.03 to 0.04 s release. Quote release times: debug is five to ten times slower.
- Cold release (87 ms): parsing 41 ms, both `evaluate` calls 18 ms, reading and hashing the worktree 15 ms.
- Warm check in the daemon (about 32 ms): both `evaluate` calls 18 ms, the worktree 10 ms, 11 repository opens 2 ms.
  The blob cache does its job: `Engine::analyze` takes about 0.1 ms per side. If larger repositories need it, keep the
  base side's findings per commit and policy, then skip the hash of files whose index stat matches.

## 2026-12-10: homonyms, one name with two meanings

- `Def.members` holds the sorted field, method and variant names. Both adapters fill it in `members.rs`, and leave it
  empty when the list would be partial (inheritance, unions, computed keys).
- New axes `exported`, `file`, `context` and `members`, and the signature `homonym`. `file` is there because TypeScript
  merges interfaces that share a name in one file. `rules/src/contexts.rs` maps files to contexts.
- Field test, empty base, all findings: pueue 2 (`Client`, `CliArguments`), zod 4.6.7 1 (`ParseContext` in v3 and v4),
  rxjs, rollup, meriyah and archagent 0. All three are real. `[[context]]` blocks for v3 and v4 clear the zod one.
- Missed: rollup's two `ImportSpecifier` types, as one inherits.
- Speed: zod takes 0.31 s cold before and after, on the same clone. That day's machine was slower than in the hotpath
  entry, so compare builds side by side, not with old numbers.
- A build from before this change rejects `[[context]]` as an unknown field.

## 2026-12-10: claims on contexts

- `claim acquire context:<name>` takes a `[[context]]` block, or a package or crate directory (`context:packages/core`).
  Names resolve like the `homonym` check: the map moved from `rules` to `core/src/contexts.rs`, since it needs only
  paths and config.
- Sibling contexts that nest (`src/**` and `src/shipping/**`) do not conflict. Layers are still plain globs, so they can.
- A context claim covers manifests too: `package.json` and `Cargo.toml` count as source files.
- A claim whose scope no longer resolves (a renamed context or layer) matches no files, so it stops blocking silently.
- The usage spec follows the clap help: `UPDATE_USAGE=1 cargo test -p archagent --bins` rewrites it.

## 2026-12-10: checks name claimed files

- `check.run` and `findings.next` add `claim` notices (`daemon/src/claims.rs`). `Report` now carries the changed side's
  snapshot, so scopes resolve without a second worktree read, and `current`, false for revisions the caller names.
- `CheckParams.session` is new. The CLI registered the agent on connect but dropped its ID; `connect_as` returns it.
  An empty `ARCHAGENT_SESSION` now counts as unset there, as it already did for `claim acquire`.
- Touched paths of a branch are base → worktree, so committed edits count until the branch is merged.
- `findings next` repeats the notice on each call: notices have no delivery marks.

## 2026-12-10: trial on psx-music

- A scratch clone of a real TS project (179 files, 4 workspace packages), picked with tokei and cccc. Its
  dependency-cruiser rules became `[[layer]]` blocks, so depcruise and cccc could serve as references.
- Clean head: both tools find no layer or cycle violation. `complexity` equals cccc on all 67 functions over 15.
- Seeded violations, one at a time: 6 of 11 caught. Missed: dynamic import, `?worker` import, unresolvable import,
  relative path into another package, orphan file. The first two are holes in `layers`; the rest are rules we lack.
- Replay of 59 commits (`X^!`, 76 s in-process): 2 enforced findings, a layer break (7154c34) and a cycle (bf3199c).
  Both were real: a610aa7 fixed them by hand four days later, just before depcruise was added.
- Noise: 35 of 113 new `complexity` findings are moved files, 24 of them in one commit. All 10 `conflicting-truth`
  findings are false, mostly one-letter script variables that differ by case.
- The remaining gaps are in the roadmap.

## 2026-12-10: dynamic, worker and JSON imports

- `lang-ts/src/nested.rs` walks the whole program with `oxc_ast_visit` (already in the lockfile through cccc-es) for
  `import()`, `import("./x").T` and `import x = require()`. The collector still reads module statements itself.
- A bundler query is cut in the adapter, so the rules only see plain specifiers.
- `import d from "./x.json" with { type: "json" }` needed no parser work, but data files are not in the snapshot. Their
  path is enough for `layers`, so they resolve without being read.
- psx-music again, with a stub JSON import on a scratch branch: 8 of the 11 seeds caught (was 6). The JSON and lazy-cycle
  seeds match depcruise. The 59-commit replay gives the same 135 findings, and the clean head stays clean.

## 2026-12-10: findings follow moved files

- `snapshot/src/moves.rs` pairs removed and added files, by blob ID first and then by shared lines. `core/src/moves.rs`
  gives each original finding the key it has at the new path, so `compare` did not change.
- Keys are matched by their parts in any order, as a move can swap the two sides of an overlap. A cycle's key is a
  directory, so cycles match by their files instead.
- Strict on purpose: a move to a stricter place stays `new` (higher level, lower budget, other layers).
- The 59 commits of psx-music again: all 35 `complexity` findings on moved files are gone, and one false
  `conflicting-truth`. The two enforced failures stay. `git diff -M` served as the reference.

## 2026-12-10: conflicting-truth compares fixed values

- `conflicting-truth` now needs one spelling (`exact-name`) and two fixed values (`fixed`, a new axis). The TS side
  reads that from the syntax tree in `lang-ts/src/fixed.rs`, as the value text cannot tell `load()` from a constant.
- The 59 commits of psx-music: the 9 false findings are gone and nothing else changed. `fixed` alone removes 8;
  the ninth was `t = 0` next to `T = ['vib', …]` in one script.
- `duplicate-definition` keeps its loose names: two copies of one computed value are still copies.
- vectors.md showed a `concept` axis in this signature that does not exist yet; corrected.

## 2026-12-10: missing files and cross-package paths

- Two new modules, `unresolved` and `package-paths`. psx-music seeds: 10 of 11 caught (was 8); only the orphan file is
  left. The 59 commits: 46 new findings, all `unresolved`, in 4 commits. In each, git has no such file at that commit.
  psx-music's main still has two (`scripts/re/fft/fftcopy` was never committed).
- Real libraries found three false positives that the unit tests missed: `./App.js` for `App.tsx` (an old resolver bug
  that also lost edges), `./config.d` for `config.d.ts`, and an ignored `x.generated.ts` imported as `.js`.
- After the fixes, copies of playwright, rollup, rxjs and zod have no false `unresolved`. zod has 6 `package-paths`
  findings and playwright 24, all real relative paths into another package.
- Do not run a check in `~/lib/<owner>/<repo>`: those folders share one git repository (174,759 files in ten of them),
  so archagent reads all of it, for over 20 minutes. Copy one library to a temporary folder and `git init` it.

## 2026-12-10: does a hooked agent listen?

- One headless Claude Code run (Sonnet 5.5) per setup, in copies of psx-music. A throwaway PostToolUse hook ran
  `findings next` after each edit. The task, "reuse the app's time formatter in `src/export`", leads to a `ui` import.
- No hook: the agent wrote the violation and did not mention it.
- `layers` at `warn`: it wrote the violation, reported it with two possible fixes, left it in and asked.
- `layers` at `enforce` (hook exit 2): it moved `fmtTime` to `src/export/time.ts`, re-exported it from `dom.ts` and
  ended with 0 findings.
- Output to improve: a `warn` finding still ends in `ok`; a clean edit still sends a full report; a repeated `FAIL` does
  not name the finding that is still open.
- Follow-up, three runs each with `layers` at `enforce` (same task and model; prototype hooks, not in the repo):

  | Hook | Finished clean | Edits per run | Mean cost | Mean output tokens |
  |---|---|---|---|---|
  | PostToolUse report | 2 of 3 (1 left the violation in and asked) | 4, 4, 1 | $0.060 | 2615 |
  | PreToolUse refusal | 0 of 3 (all wrote nothing and asked) | 1 refused | $0.041 | 1772 |
  | Layer summary at SessionStart + PreToolUse | 3 of 3 | 3, 3, 3 | $0.041 | 1762 |

- The summary did the work: with it the refusal never fired. The refusal is the safety net. The summary was written by
  hand from `archagent.toml`. The prototype takes 1.3–2.6 s per edit (two debug in-process checks).
- `unresolved` cannot refuse an edit: an agent may write the import before the file. It belongs at Stop.

## 2026-12-10: `hook claude` (`feat/claude-hook`)

- Same task and model as the hook trial, now with the real hook, release build, three runs each:

  | Setup | Finished clean | Edits per run | Mean cost | Mean output tokens | Mean turns |
  |---|---|---|---|---|---|
  | All four events | 3 of 3 | 3, 3, 3 | $0.046 | 1913 | 8.3 |
  | Without the introduction | 3 of 3 (refused once, then fixed) | 4, 4, 4 | $0.066 | 2807 | 13 |

- The refusal alone went from 0 of 3 to 3 of 3. The difference is its text: it names the layers both sides may import
  and says that the task can go on. The introduction saves the refused edit.
- Time per hook in Claude Code's log (psx-music, warm daemon): edit about 70 ms, three outliers of 240 to 440 ms; stop
  100 to 125 ms; session start about 320 ms with the daemon start. The prototype took 1.3–2.6 s per edit.
- Hook processes get `CLAUDE_CODE_SESSION_ID` and `CLAUDE_PID`, so `Agent::from_env` works in a hook as it is.
- An import of a file that does not exist has no layer, so the edit check lets it pass; `unresolved` finds it at the stop.
- `protocol.rs` passed 300 lines, so its pushed notices are in `protocol/notice.rs`. archunit globs have no `{a,b}`.

## 2026-12-11: changed rules cannot hide a finding (`feat/agreed-rules`)

- Tried a guard in `.zshenv` (`TRAPDEBUG` on the command text) for writes to `archagent.toml`. It stopped a redirection
  in zsh; a bun script and `bash -c` passed. Claude Code's sandbox (`denyWrite`) covers child processes, but only with
  the sandbox on for every command. So the check changed, not the shell: `Agreed` in `engine/src/lock.rs`.
- The first version of the hash note had two holes: a commit with `target = "<own branch>"` made the changed file its own
  base, and a file that did not parse made the hook exit 1, which does not block. Both are tested now.
- Sent findings are marked under `agreed:<key>`, as one key can be sent under both sets of rules at different levels.

## 2026-12-11: work on the base branch is checked too (`feat/session-base`)

- On `main` the base is HEAD, so one commit hid everything from the stop, not only changed rules. A fast-forward of a
  branch into `main` before the stop does the same. The end-to-end test failed on the commit before the fix; it covers both.
- `Session.start_commit` is set at the first register and `Repo::base_since` picks the base. Plain
  `merge-base(base, start)` was not enough: after a rebase it goes back to the old fork point and adds the work of others.
- `Session` is JSON in redb, so the new field needs `serde(default)` and no migration. Older sessions use the old base.
- The daemon now decides whether the rules changed, as only it knows the session. The stop asks it only when the repository
  has rules or a daemon already runs; otherwise a global hook would start a daemon in every repository.

## 2026-12-11: the hook is set up in psx-music

- Branch `feat/archagent` there has `archagent.toml` (the seven layers of its dependency-cruiser config, default levels)
  and the four hook events in `.claude/settings.json`. The first project with the hook on.
- Checked with the command from its settings, without the daemon: introduction, refusal of a `ui` import from
  `src/export`, silence on a legal edit and on a clean stop. 69 older warnings stay unchanged. No real session yet.
- The base needs an `archagent.toml` before `findings.hidden` has rules to compare with. So a looser file is only caught at
  the stop once that branch is on its `main`, or when the session began with the file committed and works on `main`.

## 2026-12-11: the daemon waits for events, no sleep loops (`feat/event-driven-daemon`)

- The user asked why an idle daemon has 18 living threads. The threads were harmless, but five timers were not: the
  file watcher (50 ms), the workers (250 ms), headroom (2 s), the idle stop (6 s) and liveness (15 s, with a `ps`).
- Now `Signal<T>` in the broker, deadlines as pure functions (`life.rs`, `changes.rs`), and process exits from the kernel.
  `Gate` is gone: a worker takes a job only below the limit, so a lower limit leaves jobs in the queue.
- Idle for 10 s in the same small repository, `top`: 395 context switches and 11 idle wakeups before, 84 and 1 after.
  The 84 are FSEvents itself: a program with only a notify watcher shows 86.
- kqueue keeps `NOTE_EXIT` once per PID, and `EVFILT_PROC` gives `ESRCH` for a PID that is gone. The session start reads
  the process start times after the watch begins, so an exit in between is an event.
- The state observers live in `state/activity.rs`: with them in `life.rs`, archunit found five module cycles.
- A file lock has no timeout, so the client blocks on `daemon.lock` in a thread and waits for that thread with one.
- The Linux part of `exits.rs` is type-checked (`-Zbuild-std`, that file alone) but has not run on Linux yet.

## 2026-12-11: the hook tells the user what it does (`feat/hook-feedback`)

- The first real session (psx-music): 11 stops, and the user read one line, "2 new warnings". The hook worked; nobody could
  see it. Claude Code shows `systemMessage` to the user only, so a line per turn costs the agent nothing.
- That session ran in `main` while the agent edited a worktree beside it. The stop checked `main` only. Now `edit.check`
  records the worktree of each edit (`Session.worktrees`), with a hash of the changed files to tell if a turn changed any.
- `build_id` read the time of the file on disk at each call. After `cargo install` over the same path the old daemon named
  the new build, so no client replaced it. The earlier replacement test used two paths and missed it. The ID is now
  `version-time`, not `version+time`, so a daemon from before the fix never matches and is replaced as well.
- The daemon kept a worktree's rules until the watcher told it that `archagent.toml` changed. A check right after the
  write used the old rules; it showed as a claims test that failed at times. The engine now compares the file at each use.
- Gaps: marks are per session and finding key, so the same finding in two worktrees is sent once. A worktree that is
  edited only through the shell is not recorded.

## 2026-12-11: live state in Claude Code (`feat/state-mod`)

- `session.watch` pushes a session's whole state after each change, `session watch` prints it, and the mod in
  `plugin/` draws it. In a real session the band changed 0.4 s after a bad import; 300 ms of that is the watcher's quiescence.
- Tried in a throwaway repo with a pseudo-terminal and pyte as the screen. Only that showed that a pane can be under
  40 columns wide, so the pane uses headings instead of a label column.
- A new folder asks for workspace trust first, with "No" as the default, and no mod loads before the answer.
- `claude plugin test`: while a `process.spawn` stub still runs, each call on a mounted site takes 0.5 s, and a test
  ends at 5 s. A streaming stub yields chunks and returns `{ value: { code, signal } }`.
- The child inherits no `CLAUDE_PID`. Without the hooks, a session that only the mod registered has no pid and no
  `SessionEnd`, so it stays open in `session list`. The mod's README asks for the hooks first.

## 2026-12-11: the state as a card (`feat/state-card`)

- The user wanted a floating card like claude-statuspane, not a line. The band now holds a rounded box at the right
  edge, sized to its longest row (34 to 64 columns), with a `▾ hide` button. It hides when the band is under 70 columns.
- A `Button` with `hover` needs a Box with a `key` around it, or AbovePrompt refuses the whole tree.
- Claude Code draws its own `[-]` band toggle at the top right, so the hidden button keeps 5 columns clear of it.

## 2026-12-11: the hook as a thin adapter (`feat/thin-hook`)

- The user wants the hook to be one entry that hands events to the daemon, and the daemon to update itself. This step
  does the first part: `hook claude` routes, registers and forwards `hook.claude`; `crates/hook` makes the answer.
- The port (`archagent_hook::Port`) has two sides: the daemon over its state, and `Local` in the CLI for
  `--no-daemon` or an unreachable daemon. The old in-process fallback per worktree is now inside the daemon's port.
- Routing stays in the adapter, as there is one daemon per repository: the edited file's worktree, else `cwd`. A
  worktree without rules here or at the base starts no daemon, but one that already runs still answers.
- No test changed: `crates/cli/tests/hook.rs` passes in both modes, so the answers are the same as before.
- Next: the plugin carries the hooks and a launcher, and the daemon builds and swaps its own binary.

## 2026-12-11: bootstrap and self-update (`feat/self-update`)

- `plugin/bin/archagent` (sh) builds once into `$ARCHAGENT_HOME` and execs; `crates/daemon/src/update.rs` rebuilds when
  the branch differs from `bin/archagent.commit`, on daemon start and on `session.register`.
- First version built the checkout's `HEAD`. A side review saw that a feature branch or an uncommitted edit there
  would then reach every project. Now both sides build `$ARCHAGENT_BRANCH` (`main`) in `$ARCHAGENT_HOME/src`.
  Smoke: a `wip` commit and an uncommitted edit started no build; a commit on `main` did, and the daemon was swapped.
- The plugin now carries the four hooks and spawns `$.plugin.root/bin/archagent`; the card has an update row.
- Smoke (temp home): bootstrap 95 s; a commit in a clone set as `ARCHAGENT_SOURCE` gave `updating archagent to dd06cc3d`,
  then the next `check run` replaced the daemon on the new build ID.
- Surprise: a rebuild with nothing new keeps the mtime (`fs::copy` and `cp` both keep it on APFS), so the build ID
  stays and the daemon is not replaced. Right, as nothing changed. The launcher now writes the key too, so the first
  daemon does not rebuild at once.
- `CLAUDE_PLUGIN_DATA` is not used: the mod spawn and the Bash `PATH` do not get it, so every entry would not agree.
- Not tested in CI: a real update needs a release build. No automated test covers `update.rs`.

## 2026-12-12: releases (`feat/releases`)

- Pushed `main` to the private repository `tjagithub/archagent`. Release mode is now the default: the launcher and the
  daemon (`update/release.rs`) follow the latest release with `gh`; `ARCHAGENT_SOURCE` keeps the branch build
  (`update/source.rs`). The key file is now `bin/archagent.from` (a tag or a commit).
- Daily check through the mtime of `$ARCHAGENT_HOME/checked`; a `.sha256` per archive; the new binary must report the
  tag's version before the swap. Attestations need a public repository or Enterprise Cloud.
- Smoke with a stub `gh` on `PATH`: bootstrap from `v0.1.0`; a `v0.1.1` with a bad checksum showed the failure on
  the card and was not swapped; `v0.1.2` was swapped; a fresh `checked` mark made no `gh release view` call.
- Surprise: the `sha256sum` fallback ran after any `shasum` failure, so a checksum mismatch showed the error of a
  program that is not on macOS. It now falls back only when `shasum` is missing. `cmd::run` no longer repeats the
  program name when its stderr already starts with it.
- Not tested: the workflow itself (no tag pushed yet) and the Linux target.
- Leftover gap: no automated test covers `update.rs`.

## 2026-12-12: `archagent update check` (`feat/update-command`)

- A release takes up to a day to reach the daemons, so `update check` asks now and installs in the CLI process,
  under the same `update.lock`. Running daemons switch at their next call (build ID). A binary the launcher does not
  run refuses with exit 2. Smoke with the stub `gh`: "up to date (v0.1.0)", then v0.1.0 → v0.1.2 with a fresh mark.
- Released v0.1.0 (run 48919818036, 4m43s; both targets). A fresh `ARCHAGENT_HOME` bootstrapped from it in 9 s
  with the real `gh`, and `update check` said up to date.

## 2026-12-12: version in the card (`feat/card-version`)

- `session.state` now carries the daemon's `version`; the card header and the pane title read `archagent v0.1.0`.
  The plugin loads from the checkout but the binary comes from a release, so the version shows only from the next one.

## 2026-12-12: mise tasks (`feat/mise-tasks`)

- `mise.toml` holds `test`, `lint`, `fmt`, `check`, `plugin`, `ci` and `update`; `mise-tasks/release X.Y.Z` bumps,
  commits, tags and pushes after `ci`. Its cheap checks (version, branch, clean tree, tag, origin) run before the build.
- mise needs `mise trust` once per checkout; jouet refuses `trust` for agents, so the user runs it.

## Tooling gotchas

- jouet hooks deny `git add .` and `git add -A` (name the paths), `git stash`, and piping build output to
  `head`/`tail`/`rg`. Commit with `jouet commit <paths> --message`.
- In the REPL, do not name a variable `log`: it shadows the logging helper.
- `git clone --local` from `/Volumes/disk` to `$TMPDIR` fails (cross-device hard links): use `--no-hardlinks`.
- A guardrail refuses any `--force` flag (`git worktree remove --force` too). Restore the files, then remove.
