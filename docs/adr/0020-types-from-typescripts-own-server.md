# 20. Types for TypeScript come from TypeScript's own server, as an optional layer

- Status: accepted
- Date: 2026-12-23

> In the context of rules about what may cross from one part of a system to another, facing values whose type only a
> type checker knows (an `any` that enters a strict layer), we decided for an optional layer that asks TypeScript 7.1's
> native API server, run by archagent as a child process, and neglected a checker of our own, a type-aware linter and
> syntax-only guesses, to achieve the types the compiler itself sees, accepting a second process, an exception to
> ADR 3, and results that depend on the TypeScript version.

## Context

- oxc parses and resolves imports but has no types. What a value is after `JSON.parse`, a call into a package or a
  narrowing `filter` is only known to a checker.
- `typescript@7.1` ships a native binary with `tsc --api`: JSON-RPC over stdio. A spike (dev notes, 2026-12-23) read
  types in milliseconds after a load of 16 to 63 ms, at 60 to 380 MB resident. It used Bun; a later one used Rust (below).
- ADR 3 rules out a Node runtime and a process boundary for TypeScript analysis. ADR 2 requires the same result for
  the same code.
- The hook runs in any repository the user opens. A binary taken from that repository's `node_modules` is code the
  repository chooses.

## Decision

### Optional, and asked for by a rule

- Off by default. Without a rule that needs types, no server starts and nothing changes.
- A repository asks for types in `archagent.toml` with the exact version it is written against, such as
  `[types]` `typescript = "7.1.2"`. A view turns the rules that need them on by path (ADR 11).

### Which binary runs

- A machine setting, as the update source is (ADR 19): the user file or `ARCHAGENT_TSC`, never `archagent.toml`.
- It names the native binary by an absolute path that resolves outside every worktree of the repository.
- A project's `.claude/settings.json` can set the variable once the user trusts the folder. Such a folder can
  also add hooks, so trust is the boundary here; the path rule stops the binary from arriving with the code.
- Its version must equal the repository's. A machine may list one binary per version.
- It starts without `--runExternalCode`, so a project's plugins do not run.

### When it runs

- With the rules that run when work is finished, and in `check run`. Never in `edit.check`.
- The daemon owns the child, one per TypeScript project in use, and stops it when idle. `--no-daemon` starts and
  stops its own. Load and queries have a time limit and the child a memory limit (ADR 15).
- Each check takes a new server snapshot. `updateSnapshot` answered from old text in the first spike.

### What it reads

- Files of a snapshot go to the server as a file system layer over the disk, so a base is typed without a checkout.
  A file the snapshot lacks is hidden. Paths are canonical: a
  layer keyed by a symlinked path (`/var` on macOS) is silently ignored. Workspace packages linked into `node_modules` resolve to the snapshot too.
- Installed packages and build output are read from disk, for both sides alike. A base is therefore typed against
  today's dependencies.
- Unresolved packages turn into `any`. If a `package.json` declares a package that is not installed, types are unavailable (decision log, 2026-12-24).

### What a change cannot hide

- A change is also typed under the base commit's `tsconfig` files, as it is checked under the base commit's rules.
- A file a type rule covers that belongs to no project is a finding.
- archagent opens every project a solution `tsconfig.json` references. Opening only the root left all of
  optilint's files in no project.
- A cast (`as Foo`) is accepted: it is visible in the diff, and judging it is another rule.

### What rules may ask

- Types are facts for rules that pass the scope test: what crosses a boundary. Type errors stay with `tsc`.
- The first rule, `any` crossing into a strict path, is defined before it is built: which positions count. A finding
  key names path and symbol, never a printed type, which a new version may word differently.

### When there are no types

- A missing binary, a wrong version or a server that fails is one message naming the cause.
- If a rule that needs types is at `enforce`, `check run` fails and the end of the turn is held once, as for a
  finding. A check that did not run is not a pass.
- A recorded finding set (ADR 16) names the TypeScript version and the lockfile, and none is recorded when a type
  rule did not run.

### Tested before acceptance

A Rust client with `serde_json` alone (dev notes, 2026-12-23): a layer adds a file, hides one and redirects a
workspace link; two runs agree; optilint's five source projects load and answer 1248 type queries in about 0.4 s.
Not tested: the time and memory limits, several worktrees at once, installation in CI.

## Consequences

- TypeScript rules can follow a type across a boundary. Rust types stay out: the compiler already guards most of
  what these rules would, and rust-analyzer would be a decision of its own.
- ADR 3 keeps holding for graph and complexity, which stay in process.
- A TypeScript upgrade can add or remove findings. The version in `archagent.toml` makes that a reviewed change.
- A dependency upgrade changes both sides of a comparison, so a finding it causes can show as unchanged.
- CI that enforces a type rule has to install TypeScript and set `ARCHAGENT_TSC`.
- The API is young and can change between minor versions; each one archagent accepts has to be tested.

## Alternatives considered

- A checker in Rust: years of work, and it would disagree with `tsc`.
- A type-aware linter (`typescript-eslint`, `oxlint` with `tsgolint`): reports its own rules, not facts our rules
  can combine with layers.
- The language server protocol: hover text, not types.
- Syntax only (an explicit `any`, a bare `JSON.parse`): misses types that flow in, and flags declarations that are
  narrowed later. Cheap, and still open as a first rule without this layer.
