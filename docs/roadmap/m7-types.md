# Milestone 7: types from TypeScript's server

ADR 20. Off by default; without a type rule nothing changes. One branch per step.

## 1. The server

- `[types] typescript = "X.Y.Z"` in `archagent.toml`; the binary from the user file or `ARCHAGENT_TSC`.
- Refuse a relative path, a path inside a worktree and another version. Never pass `--runExternalCode`.
- A Rust JSON-RPC client; the daemon owns the child and stops it when idle. `--no-daemon` owns its own.
- Time limit on load and queries, memory limit on the child.
- Open the projects a solution `tsconfig.json` references; canonical paths everywhere.

Done when a test starts a real server, reads a type and stops it, and each refusal names its cause.

Built 2026-12-24 (`lang_ts::server`), except the daemon's ownership of the child: nothing asks for types before step 3,
so it is wired there. The real-server test is ignored unless run with `--run-ignored all` and `ARCHAGENT_TSC`.

## 2. Snapshots

- A snapshot is a new server snapshot with a layer: changed files added, missing files hidden, workspace links
  redirected.
- The base is typed from its blobs; a change also under the base's `tsconfig` files.
- A declared package that is not installed makes types unavailable.

Done when base and worktree give different types for one changed file, without a checkout.

Built 2026-12-24 (`Engine::layer`, `Engine::missing_packages`). Step 3 calls both.

## 3. The `any` rule

- Flags an `any` that enters a covered path: an import, a call's result from another layer or package, a parameter of
  an exported function (decision log, 2026-12-23). Casts are accepted.
- A covered file in no project is a finding. Keys name path and symbol.
- Findings read as [Finding messages](../arc42/08-concepts/diagnostics.md) says.
- At `enforce`, unavailable types fail `check run` and hold the end of a turn once.
- Recorded sets name the TypeScript version and lockfile; none is recorded when the rule did not run.

Done when the rule runs on optilint and psx-music and each finding is read by hand for false positives.

## Open

- The rule's name and its key in `archagent.toml`.
- Installing TypeScript in CI.
- Several worktrees at once: one server each or one shared.
