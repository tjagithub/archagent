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

## Tooling gotchas

- jouet hooks deny `git add .` and `git add -A` (name the paths), `git stash`, and piping build output to
  `head`/`tail`/`rg`. Commit with `jouet commit <paths> --message`.
- In the REPL, do not name a variable `log`: it shadows the logging helper.
