# CLI

Grammar: `archagent <noun> <verb> [--param]`.

| Noun | Verbs |
|---|---|
| `daemon` | `start`, `stop`, `status` |
| `check` | `run [<range>] [--view] [--extent change\|touched\|global] [--accept <key>]... [--no-daemon]` |
| `findings` | `next [<range>] [--view] [--session] [--extent] [--budget]`, `ack <key>...`, `defer <key>... [--reason]` |
| `events` | `watch [--view]` |
| `session` | `register [--parent] [--client] [--label]`, `end [<id>]`, `list [--all]`, `tree [--all]` |
| `claim` | `acquire <context:name, layer:name or glob> [--reason] [--force]`, `release <id>...`, `list [--all]` |
| `worktree` | `list`, `status`, `conflicts` |
| `merge` | `order` |
| `vector` | `show <path\|view> [--compare]`, `compare <a> [<b>]`, `bisect <a>..<b>` |
| `graph` | `query`, `impact` |
| `term` | `resolve` |
| `place` | `suggest` |
| `baseline` | `record [<rev>]`, `show [<rev>]`, `push [<remote>]`, `fetch [<remote>]` |
| `module` | `list`, `enable`, `disable`, `explain` |
| `view` | `open [--name] [--path <glob>]... [--base] [--extent] [--budget] [--raise <module>=<level>]... [--parent] [--session]`, `close [<id>]`, `show <path>`, `tree [--all]` |
| `snapshot` | `list`, `compare <a> [<b>]` |
| `commit` | `report <sha>`, `simulate <sha> --onto <ref>` |
| `lsp`, `mcp` | `serve` |
| `usage` | (none): prints the usage spec |

Every command goes through the repository daemon and starts it when needed. `--no-daemon` or
`ARCHAGENT_NO_DAEMON=1` runs the engine in-process.

`archagent usage` prints a [usage](https://usage.jdx.dev) spec (KDL) with an `effect` (`read` or `write`) on
every command, so agents can tell inspection from change. Completions: `usage generate completion zsh archagent
-f <(archagent usage)`. The spec is `crates/cli/archagent.usage.kdl`; a unit test keeps it equal to the clap
definitions, and `UPDATE_USAGE=1 cargo test -p archagent` rewrites it.

Exit codes: 0 ok, 1 an enforced finding is new or worse, 2 usage or configuration error, 3 no daemon (`daemon status`).

Snapshot names and ranges follow `git diff`: `base`, `head`, `staged`, `worktree`, any ref,
`A..B`, `A...B` and `<sha>^!`. See [snapshots.md](snapshots.md).

## Baselines and accepts

`baseline record` stores a commit's findings in `refs/notes/archagent`; `check` reuses them for that commit as base
while the build and `archagent.toml` are the same. `baseline push` and `fetch` share the notes with a remote.

A new or worse finding prints its `key`. `--accept <key>` accepts it for one run. An `Archagent-Accept: <key>`
trailer on a commit of the change accepts it when the base enables trailers:

```toml
[check]
accept_trailers = true
```

See [ADR 16](../../adr/0016-recorded-findings-in-git-notes-and-reviewed-accepts.md).

## Runtime views

```sh
export ARCHAGENT_VIEW=$(archagent view open --name billing --path 'src/billing/**' --raise layers=enforce)
archagent check run          # through the view: its paths, levels, base, extent and budget
archagent view close         # prints the roll-up; exit 1 when the view fails
```

A view opened inside another (`ARCHAGENT_VIEW` set, or `--parent`) narrows it. A top-level view belongs to the
calling agent's session and closes with it. Views need the daemon. See [views.md](views.md).

`findings next` inside the view sends the findings it has not sent yet, one budget at a time. `findings ack <key>`
or `defer <key>` stops a finding from coming back until it changes; deferred keys go to the parent at close.
