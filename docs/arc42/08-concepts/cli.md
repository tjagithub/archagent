# CLI

Grammar: `archagent <noun> <verb> [--param]`.

| Noun | Verbs |
|---|---|
| `daemon` | `start`, `stop`, `status` |
| `check` | `run [<range>] [--view] [--extent change\|touched\|global] [--no-daemon]` |
| `findings` | `list [--view] [--extent]`, `next`, `ack`, `defer` |
| `events` | `watch [--view]` |
| `session` | `register [--parent] [--client] [--label]`, `end [<id>]`, `list [--all]`, `tree [--all]` |
| `claim` | `acquire`, `release`, `list` |
| `worktree` | `list`, `status`, `conflicts` |
| `merge` | `order` |
| `vector` | `show <path\|view> [--compare]`, `compare <a> [<b>]`, `bisect <a>..<b>` |
| `graph` | `query`, `impact` |
| `term` | `resolve` |
| `place` | `suggest` |
| `baseline` | `show`, `update` |
| `module` | `list`, `enable`, `disable`, `explain` |
| `view` | `open`, `close`, `show <name\|path>`, `tree` |
| `snapshot` | `list`, `compare <a> [<b>]` |
| `commit` | `report <sha>`, `simulate <sha> --onto <ref>` |
| `lsp`, `mcp` | `serve` |

Every command goes through the repository daemon and starts it when needed. `--no-daemon` or
`ARCHAGENT_NO_DAEMON=1` runs the engine in-process.

Exit codes: 0 ok, 1 an enforced finding is new or worse, 2 usage or configuration error, 3 no daemon (`daemon status`).

Snapshot names and ranges follow `git diff`: `base`, `head`, `staged`, `worktree`, any ref,
`A..B`, `A...B` and `<sha>^!`. See [snapshots.md](snapshots.md).
