# Known gaps

What the shipped milestones do not cover yet. Remove a line when a change closes it.

- A git hook runs `check run` before the commit exists, so an `Archagent-Accept-Rules` trailer cannot pass it there;
  `--accept` takes the finding keys instead. A check through a view keeps the worktree's rules alone.
- Work committed straight to the base branch moves the base. A session knows where it began, so the stop hook still
  checks that work. Without the daemon, in `check run`, and in a repository with no commit at the start, it is missed.
- Commits of others that a session pulls into the base branch count as its work, so their findings can stop it once.
- `edit.check` does not read `Archagent-Accept` trailers, so an accepted finding that is gone is refused when written again.
- The Stop hook repeats its note about a changed `archagent.toml` at every stop until the change is on the base branch
  and a new session starts.
- Without `origin/HEAD` (no remote, or not a clone) and without a `main` branch, a branch that commits an
  `archagent.toml` with itself as `target` agrees to its own rules. A session that began before that commit still sees it.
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
- An import through a symbolic link resolves to the link, not to its target, so `layers` and `cycles` miss that edge.
- No rule finds orphan files (files that nothing imports). It needs a list of entry points first.
- Bare imports of workspace packages resolve through `package.json` `exports` (or `source`/`module`/`main`).
  tsconfig `paths` and `baseUrl` come from the nearest `tsconfig.json`/`jsconfig.json`, and `#x` imports from the
  nearest `package.json`. Not read: `include`/`files` (a file in a named config such as `tsconfig.app.json`),
  `extends` of a package (`@tsconfig/node20`), `references` and `rootDirs`.
- A cycle that spreads is matched by the files of its old shortest loop. If fewer than two of them stay in the group, it
  is `new`. A larger type-only group around a runtime loop is not reported until that loop is gone.
- An import that is used only as a type but not marked `type` counts as a runtime import in `cycles`.
- `shadowing` reads only top-level definitions, so a local that hides an import is not seen.
- Names bound by destructuring (`export const { a, b } = load()`) are not TS definitions or symbols, so no rule sees
  them and an edit to one claims nothing.
- `homonym` compares only complete member lists, so a type that inherits is never compared (rollup's two
  `ImportSpecifier`). `export { X }` after the declaration does not count as exported.
- Rust paths: `#[path]` attributes, macro bodies and paths inside inline modules are not followed; a path
  through a `pub use` re-export resolves to the re-exporting file.
- `markdown:links` reports relative routes of a site (`./page` for `page-js.md`) and anchors that its generator makes,
  until step 4 reads the site's config; Docusaurus routes are skipped. A `[[view]]` can turn the rule off for those documents.
- A Docusaurus config is found but not read. Pages it takes from elsewhere (`path: "../docs"`) are judged as GitHub's, so
  `:::` there is a finding until a `[[markdown]]` block names `docusaurus`.
- The daemon does not recheck when a linked file that no adapter reads, such as an image, is deleted.
- `/clear` ends the session only in the repository of the conversation's directory; one it also edited in another
  repository keeps it until the process exits. Claude Code gives `SessionEnd` 1.5 s, so a busy daemon may miss it.
- A claim outlives the commit of the work it protects, until its session ends. In a shared worktree the notice then says
  that the edit may be the claimant's, though its work is committed.
- A conversation that Claude Code continues in another process (`continued-in` in the transcript) gets a new session.
  The old one keeps its claims while its process runs, so the conversation meets its own claims.
- The blob-ID cache never evicts entries.
- The daemon's footprint stays at its high-water mark (about 28 MB on zod, 4.4 MB live): macOS malloc keeps
  fragmented regions and ignores pressure relief. Fewer long-lived allocations amid parse churn would help.
- cccc-es parses each TS file a second time in its own arena; it needs an entry point that takes a parsed program.
- Recursive watches are cheap with FSEvents. With inotify they cost one watch per directory, including ignored ones.
- Staged changes and new commits do not trigger a recheck; only worktree files do.
- Levels such as `tests` match paths only, so a `#[cfg(test)] mod tests` inside a source file gets the rules of
  production code. The Rust adapter already recognizes `cfg(test)`, and facts hold symbol spans to build on.
- The trial merge does not compare a file that one session deleted or renamed and another changed. Git reports that
  conflict only at the merge.
- Nothing limits what a session may edit: claims only protect it from other sessions. A parent agent cannot give a
  subagent a write scope ("these crates, test code only") that the hook enforces; "test code only" needs the line above.
- A folder's `archagent.toml` that is written while the daemon loads that worktree's engine, as during a checkout, is
  seen only if the watcher reports it. The root file is reread at each use.
- The SKOS vocabulary (ADR 10) is not built and is in no milestone, so `homonym` has no preferred names to check
  against and a claim cannot name a concept.
