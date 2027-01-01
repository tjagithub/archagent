# Development notes

A log of what was built and learned, one file per day. Decisions go to `docs/adr/README.md`; gaps go to
`docs/roadmap/gaps.md`.

Add an entry to today's file (`YYYY-MM-DD.md`, `## <what>` with the branch) per milestone or surprise, and its title
below. Reference that stays true goes to its own file instead:

- [gotchas.md](gotchas.md): tooling gotchas (jouet, git, the REPL)
- [profiling.md](profiling.md): profiling with hotpath, and the first timings

## [2026-12-08](2026-12-08.md)

- milestone 1, in-process engine (`feat/first-slice`, d75c722)
- milestone 2, daemon (`feat/daemon`, 80e0490)
- load review of the milestone 2 daemon
- a load test crashed the host
- running limit from headroom
- archunit for our own architecture
- milestone 3, sessions
- what pueue's daemon teaches
- what jouet already does (Rust, 0.0.5, source in the cargo registry)
- other jdx tools worth borrowing from
- milestone 3, agent identity and liveness
- Rust adapter, and archagent checks itself
- cycle rule
- machine-wide permits

## [2026-12-09](2026-12-09.md)

- baselines in git notes, and accepts
- usage spec
- self-check clean
- runtime views
- findings next, ack, defer
- claims on layers and globs
- field test on zod (monorepo, three worktrees)
- snapshots without text, one parse arena per thread
- daemon memory after checks
- lean check JSON
- workspace package imports
- stable cycle keys
- less shadowing noise
- milestone 3 step 4, event log
- milestone 3 step 5, notification names
- milestone 3 step 6, gix

## [2026-12-10](2026-12-10.md)

- tsconfig paths, baseUrl and `#` imports
- profile with hotpath
- homonyms, one name with two meanings
- claims on contexts
- checks name claimed files
- trial on psx-music
- dynamic, worker and JSON imports
- findings follow moved files
- conflicting-truth compares fixed values
- missing files and cross-package paths
- does a hooked agent listen?
- `hook claude` (`feat/claude-hook`)

## [2026-12-11](2026-12-11.md)

- changed rules cannot hide a finding (`feat/agreed-rules`)
- work on the base branch is checked too (`feat/session-base`)
- the hook is set up in psx-music
- the daemon waits for events, no sleep loops (`feat/event-driven-daemon`)
- the hook tells the user what it does (`feat/hook-feedback`)
- live state in Claude Code (`feat/state-mod`)
- the state as a card (`feat/state-card`)
- the hook as a thin adapter (`feat/thin-hook`)
- bootstrap and self-update (`feat/self-update`)

## [2026-12-12](2026-12-12.md)

- releases (`feat/releases`)
- `archagent update check` (`feat/update-command`)
- version in the card (`feat/card-version`)
- mise tasks (`feat/mise-tasks`)
- dev notes split by day (`docs/split-dev-notes`)
- Markdown rules proposed (`docs/adr-markdown`)
- Coordination between sessions proposed (`docs/adr-coordination`)
- Claims between sessions: steps 1 and 2
- User-level setup decided (`docs/adr-user-setup`)
- Symbol claims: step 3
- Tests for every crate (`test/crate-coverage`)

## [2026-12-18](2026-12-18.md)

- what the stopped coverage agents did (`test/crate-coverage`)
- an edit claims the symbols it changes (`feat/edit-claims`)
- every command of the cli is tested (`test/cli-coverage`)

## [2026-12-19](2026-12-19.md)

- the daemon's refusals, its client and the self-update are tested (`test/daemon-coverage`)
- the TypeScript adapter is tested on every branch (`test/lang-ts-coverage`)
- snapshots are tested without a repository, a revision or a remote that agrees (`test/snapshot-coverage`)
- the engine is tested with views, other builds and other default branches (`test/engine-coverage`)
- a check names a symbol it uses that another session changes (`feat/import-overlap`)
- an edit that would not merge with another session's is refused (`feat/trial-merge`)
- a function without a name is named by its place (`fix/anonymous-function-names`)
- the first minor release did not resolve (`fix/release-path-versions`)
- claims on lines of files no adapter reads (`feat/line-claims`)

## [2026-12-20](2026-12-20.md)

- new warnings reach the agent (`feat/warnings-reach-agent`)
- Markdown, step 1: parser trial and `lang-md` (`feat/lang-md`)
- Markdown, step 2: dialects and `markdown:dialect` (`feat/md-dialects`)

## [2026-12-21](2026-12-21.md)

- Markdown, step 3: links (`feat/md-links`)
- `/clear` releases claims (`fix/session-end`)
- `claim list --all` marks lapsed claims (`feat/claim-list-ended`)
- Markdown, step 4: site dialects (`feat/md-site-dialects`, `feat/md-config-narrowing`)
- A new session of a process ends the older one (`fix/one-session-per-process`)
- Markdown, step 5: kinds, first slice (`feat/md-kinds`), ADR (`feat/md-adr`), the other kinds (`feat/md-facts`), layered settings (`feat/layered-settings`)

## [2026-12-22](2026-12-22.md)

- milestone 6, step 6: prompts in `init` (`feat/init-prompts`)
- milestone 6, step 7: the `/archagent:init` skill (`feat/init-skill`)
- the launcher reads the user file (`fix/launcher-user-file`)
- a folder's rules stand alone (`fix/folder-rules-alone`)
- findings for imports across a folder's edge (`feat/crossing-advice`)
- the `coupling` rule (`feat/coupling`)
- `config show <path>` dropped (`docs/drop-config-show-path`)
- messages give Claude Code's name for a session (`feat/peer-names`); a flaky claims test
- a new worktree judged without rules (`fix/claims-flake`)
- the stop finds worktrees changed through the shell (`feat/shell-worktrees`)
- `check run` holds a change to the base's rules (`feat/check-base-rules`)

## [2026-12-23](2026-12-23.md)

- spike: type information from TypeScript 7.1's native API (`docs/type-spike`)
- spike: how an agent reads an `any` finding (`docs/any-message-spike`)
- session start: choose a fix with the other places in mind (`feat/intro-same-cause`)
- wording rules for findings (`docs/message-style`)
- ADR 20, types from TypeScript's server: review and Rust client test (`docs/adr-types`)

## [2026-12-24](2026-12-24.md)

- milestone 3 closed; concept claims wait for a vocabulary (`docs/close-m3`)
- milestone 7 step 1: the TypeScript server client (`feat/types-server`)
- milestone 7 step 2: snapshots as layers (`feat/types-snapshots`)
- milestone 7 step 3: the `types:any-crossing` rule (`feat/types-any`)

## [2026-12-27](2026-12-27.md)

- changed blocks count apart for claims (`fix/claim-blocks`)

## [2026-12-28](2026-12-28.md)

- a release must survive an update from the last one (`test/release-upgrade`)

## [2026-12-31](2026-12-31.md)

- the repository is public (`main`)

## [2027-01-01](2027-01-01.md)

- a Docusaurus dialect, and explicit heading IDs as anchors (`fix/docusaurus-dialect`)
- History rewritten
- repeated warnings are one line (`fix/default-levels`)
- findings have names, and `archagent explain` (`fix/default-levels`)
- Markdown rules and cycles through types only warn (`fix/default-levels`)
