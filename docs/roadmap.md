# First slice

## Milestone 1: in-process engine (done)

- Crates: `core` (config, levels, views, findings, delivery), `snapshot` (gix; the git CLI only for notes writes, fetch and push), `lang-ts` (oxc, cccc-es), `rules`, `engine`, `cli`.
- Snapshots `base`, `head`, `staged`, `worktree` and any revision, compared with git diff grammar.
- TS extractor: imports, top-level definitions, function complexity.
- Axes `name`, `exact-name`, `scope`, `visible-name`, `kind`, `namespace`, `value`, later `exported`, `file`, `context`, `members`, `fixed`. Signatures `conflicting-truth`, `duplicate-definition`, `shadowing`, later `homonym`, and `[[signature]]` blocks. A signature with an unknown axis is disabled with a notice.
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
- Machine-wide permits: every check, in any daemon or `--no-daemon` run, holds a slot file lock (after mbx).

## Milestone 2c: Rust adapter (done)

- `lang-rust`: syn facts (items, `use` trees, qualified paths), cccc-rs complexity, crate names from Cargo manifests.
- Fact types moved to `core::facts`; the engine picks the adapter by file name.
- Rust paths resolve to module files through `crate`, `self`, `super` and workspace crate names.
- `archagent.toml` at the root checks archagent itself: crate layers, and a protocol that does not know the daemon.
- `cycles` rule: strongly connected file groups, shortest loop as evidence, group size as the metric. Enforced here.

## Milestone 2d: baselines (done)

- `baseline record|show|push|fetch`: findings per commit in git notes, reused by `check` for the same build and policy.
- `check run --accept KEY` and `Archagent-Accept` trailers (when the base allows them), shown with their source (ADR 16).
- `archagent usage`: a usage spec with read/write effects per command, checked against clap by a test.

## Milestone 2e: Claude Code hooks (done)

- `hook claude`: an introduction at session start, refusal of an edit that breaks a layer, one check when the agent stops.
- `edit.check`: judges the text a file would have, before it is written.
- Import rules `enforce` by default. Changes to `archagent.toml` go to the user, by hash.
- `findings.hidden`: what a changed `archagent.toml` lets pass and the rules of the base refuse.
- `session watch` and the mod in `plugin/`: a live state card above the prompt, the `/archagent` pane, toasts.

## Milestone 3: sessions and views

1. Done: `session register|end|list|tree`, client keys and parent sessions, in a redb store.
2. Done: runtime views, `view open|close|tree` and `check run --view`, with roll-ups of closed views.
3. Done: `findings next|ack|defer`, once per view or session; claims on contexts, layers and path globs; claim notices in checks.
   Open: claims on concepts; overlap through imports.
4. Done: an event log in redb, `seq` on each event, `events watch --since N` replays, then goes on live.
5. Done: pushed notifications are `findings.changed` and `view.closed` (with the roll-up), both logged and replayed.
6. Done: gix reads revisions, trees, the index, untracked files, blobs, worktrees, notes and trailers (ADR 6).
   Open: writing and merging notes, fetch and push still run the git CLI; gix has no push and no notes merge.

## Milestone 4: Markdown (proposed, ADR 17)

1. `lang-md`: a parser trial (markdown-rs, comrak) on these docs and an Obsidian vault; facts and syntax uses;
   `markdown:structure`.
2. Dialects `commonmark`, `gfm`, `github`, `obsidian`, `agent`: the matrix with a fixture per feature, detection,
   the intersection for two renderers; `markdown:dialect` in `edit.check`.
3. `markdown:links`, with Obsidian's resolution and `@path` imports.
4. `mdx`, `pandoc`, `quarto`, `hugo`, `jekyll` from their config; a trial on a real site.
5. Kinds: ADR, CHANGELOG, `SKILL.md`, `AGENTS.md`/`CLAUDE.md`, `llms.txt`; then LICENSE, CODE_OF_CONDUCT and site
   frontmatter.

## Known gaps

- Both sides of `check run` use the `archagent.toml` of the worktree, so a looser file passes its own violations there,
  in a git hook and in CI. Only `hook claude` also checks under the rules of the base.
- Work committed straight to the base branch moves the base. A session knows where it began, so the stop hook still
  checks that work. Without the daemon, in `check run`, and in a repository with no commit at the start, it is missed.
- Commits of others that a session pulls into the base branch count as its work, so their findings can stop it once.
- `edit.check` does not read `Archagent-Accept` trailers, so an accepted finding that is gone is refused when written again.
- The Stop hook repeats its note about a changed `archagent.toml` at every stop until the change is on the base branch
  and a new session starts.
- A complexity finding that crosses its budget is `new` and has no before value. It should show the original metric.
- Not read as imports: `require()`, `new URL("./w.ts", import.meta.url)` and `import.meta.glob`. An `import()` with a
  computed specifier is skipped.
- `unresolved` is silent where the target could be something else: a missing file in a workspace package imported by
  name (`@w/util/src/gone`), an alias with several targets or one that could be an npm name (`lib/*`), and a JSON
  file through `baseUrl`.
- `unresolved` reads git's ignore rules as they are now. The daemon does not recheck when only a data file or
  `.gitignore` changes.
- Findings follow a moved file, not code moved between files: a function split into another file is `new` there.
  An `Archagent-Accept` trailer names the old key, so it stops matching when the file moves later in the branch.
- `conflicting-truth` misses one fact under two spellings (`maxRetries = 3`, `MAX_RETRIES = 5`), and a value that uses an
  imported constant (`5 * SECOND`), as each file is read on its own.
- No rule finds orphan files (files that nothing imports). It needs a list of entry points first.
- Bare imports of workspace packages resolve through `package.json` `exports` (or `source`/`module`/`main`).
  tsconfig `paths` and `baseUrl` come from the nearest `tsconfig.json`/`jsconfig.json`, and `#x` imports from the
  nearest `package.json`. Not read: `include`/`files` (a file in a named config such as `tsconfig.app.json`),
  `extends` of a package (`@tsconfig/node20`), `references` and `rootDirs`.
- A cycle is keyed by its members' common directory. A cycle that spreads into a parent directory gets a new key.
- `shadowing` reads only top-level definitions, so a local that hides an import is not seen.
- `homonym` compares only complete member lists, so a type that inherits is never compared (rollup's two
  `ImportSpecifier`). `export { X }` after the declaration does not count as exported.
- Rust paths: `#[path]` attributes, macro bodies and paths inside inline modules are not followed; a path
  through a `pub use` re-export resolves to the re-exporting file.
- The blob-ID cache never evicts entries.
- The daemon's footprint stays at its high-water mark (about 28 MB on zod, 4.4 MB live): macOS malloc keeps
  fragmented regions and ignores pressure relief. Fewer long-lived allocations amid parse churn would help.
- cccc-es parses each TS file a second time in its own arena; it needs an entry point that takes a parsed program.
- Recursive watches are cheap with FSEvents. With inotify they cost one watch per directory, including ignored ones.
- Staged changes and new commits do not trigger a recheck; only worktree files do.

# Open questions

- Default budget per message, and the value of *k* for heading warnings.
- Weights for axis similarity, and the overlap threshold.
