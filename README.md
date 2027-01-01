<h1 align="center">archagent</h1>

<p align="center">Keep coding agents on your architecture.<br>
<a href="docs/arc42/08-concepts/modules.md">Rules</a> · <a href="docs/arc42/08-concepts/cli.md">CLI</a> · <a href="plugin/README.md">Claude Code plugin</a> · <a href="docs/roadmap/README.md">Roadmap</a></p>

An architecture checker for TypeScript, Rust and Markdown, built for coding agents. It refuses edits that break your layers and catches what drifts: import cycles, broken links, duplicate definitions, constants with two values, functions that are too complex.

- **Deterministic:** the same code and rules give the same findings. No model is involved.
- **Refused before it's written:** an edit with a forbidden import never reaches the file, and the agent is told how to fix it.
- **Only what got worse:** findings compare a change with its base, so an old codebase can adopt it without a cleanup first.
- **Safe in parallel:** an edit claims the symbols it changes, and one that wouldn't merge with another session's worktree is refused.
- **Hard to loosen:** an agent's edit to the rules file goes to you, and the change is still checked against the rules it started from.

## Usage

Install the plugin in Claude Code 2.1.287 or later:

```sh
git clone https://github.com/tjagithub/archagent.git
claude plugin marketplace add ./archagent
claude plugin install archagent@archagent
```

Then run `/archagent:init` in your project. Claude proposes layers, writes `archagent.toml` once you agree, and every session is checked after you commit it.

When an agent imports `db` from `domain`, it gets this instead of a written file:

```text
archagent refused this edit. Nothing was written.
  src/domain/order.ts:1  src/domain/order.ts (domain) imports src/db/orders.ts (db). Layer domain may import only: domain [forbidden-layer-imports]
    fix: Move the code it needs into a layer that domain and db may both import (domain), or depend on an interface owned by domain and implement it in db.
```

## Rules

Layers say what may import what:

```toml
[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "db"
paths = ["src/db/**"]
may_import = ["domain"]
```

Every rule has a level, which a `[[view]]` can change for some paths:

| Level | What happens | Default for, among others |
|---|---|---|
| `enforce` | the check fails, and the agent is sent back once to fix it | `layers`, `cycles`, `unresolved`, `package-paths` |
| `warn` | the agent is told once | `complexity`, `signature:duplicate-definition` |
| `observe` | recorded, no message | |
| `off` | not computed | `types:any-crossing` |

A finding ends with its name in brackets, and a name takes a level too, so one kind can be off while its rule stays on:

```toml
[modules]
skipped-headings = "off"
```

## Command line and CI

The plugin downloads the binary to `~/.local/share/archagent/bin` on first use, with [`gh`](https://cli.github.com) logged in to any GitHub account. With that folder on your `PATH`:

```sh
archagent check run                                  # check your change against its base
archagent --no-daemon check run origin/main...HEAD   # check a branch in CI
archagent init --from hexagonal --dry-run            # preview a starter archagent.toml
archagent view show src/domain/order.ts              # show the rules for one path
archagent explain skipped-headings                   # say why a finding is reported
```

`check run` exits 1 when an enforced finding is new or worse. A warning repeated in three or more places is one line; `--verbose` lists each. `--json` prints output for scripts.

Releases cover macOS on Apple silicon and Linux on x86-64. Elsewhere, or without `gh`, the plugin builds from the checkout with `cargo`.

## Documentation

- [Rules and levels](docs/arc42/08-concepts/modules.md): every built-in rule and how to configure it.
- [CLI](docs/arc42/08-concepts/cli.md): commands, hooks, settings and updates.
- [Claude Code plugin](plugin/README.md): the live card, the `/archagent` pane and install options.
- [Sessions and claims](docs/arc42/08-concepts/sessions-and-claims.md): how parallel agents stay out of each other's way.
- [Architecture](docs/arc42/README.md) and [decisions](docs/adr/README.md): how it is built, and why.
- [Known gaps](docs/roadmap/gaps.md): what it doesn't catch yet.
