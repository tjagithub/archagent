# archagent

**Architecture rules that coding agents can't talk their way past.**

Coding agents write working code quickly, and quietly wear down the structure around it: a domain type that imports the
database, a second definition of the same constant, two sessions rewriting one function. archagent checks every change
against rules you commit, refuses the edits that break a boundary, and tells the agent how to fix them.

It is one Rust binary with a Claude Code plugin. It is deterministic: the same code and rules give the same findings,
with no model involved.

## See it work

Your rules say that `domain` may not import `db`. An agent tries it anyway:

```text
archagent refused this edit. Nothing was written.
  src/domain/order.ts:1  src/domain/order.ts (domain) imports src/db/orders.ts (db). Layer domain may import only: domain
    fix: Move the code it needs into a layer that domain and db may both import (domain), or depend on an interface owned by domain and implement it in db.
    key: layers:src/domain/order.ts:src/db/orders.ts
The task can go on: apply the fix, then make this edit without the import.
```

The agent gets the reason and a way forward, and you don't have to catch it in review.

## What you get

- **Boundaries that hold.** Declare your layers and what each may import. Forbidden imports are refused before they are
  written; import cycles and imports of missing files are caught before the agent finishes.
- **Only what the change made worse.** Findings compare your work with its base, so you can adopt archagent in an old
  codebase without fixing it first.
- **Parallel sessions that stay mergeable.** An edit claims the symbols it changes. Another session that touches them
  has to ask, and an edit that would not merge with another worktree is refused.
- **Early warning on drift.** Complex functions, duplicate definitions, constants with two values, and one name used for
  two different things.
- **Docs that work.** Broken links and anchors, Markdown that its renderer does not show, and malformed `SKILL.md` files.
- **Rules that agents can't loosen unnoticed.** An edit to `archagent.toml` goes to you, and a change is also held to the
  rules it started from.
- **A live view.** In Claude Code, a card above the prompt shows worktrees, findings and claims as they change.

It never rewrites your code. It reports or refuses, and whoever wrote the code decides how to fix it.

## Get started

You need Claude Code 2.1.287 or later, and [`gh`](https://cli.github.com) logged in to an account that can read this
private repository.

1. Install the plugin:

   ```sh
   gh repo clone tjagithub/archagent
   claude plugin marketplace add ./archagent
   claude plugin install archagent@archagent
   ```

2. Start Claude Code in your project and run `/archagent:init`. Claude proposes layers from your workspace, explains them,
   and writes `archagent.toml` once you agree.
3. Commit `archagent.toml`. From then on, every session in the repository is checked.

The first run downloads the latest release to `~/.local/share/archagent/bin/archagent`, and it keeps itself up to date.
Releases cover macOS on Apple silicon and Linux on x86-64; elsewhere it builds from the checkout, which needs `cargo`.

## Write your rules

```toml
[modules]
layers = { level = "enforce" }
complexity = { level = "warn", max_cognitive = 15 }

[[layer]]
name = "domain"
paths = ["src/domain/**"]

[[layer]]
name = "db"
paths = ["src/db/**"]
may_import = ["domain"]

[[view]]
name = "legacy"
paths = ["legacy/**"]
layers = "warn"
```

Each rule is `off`, `observe`, `warn` or `enforce`, and a `[[view]]` sets other levels for some paths.
`archagent init` starts you from a template: `rust-workspace`, `ts-monorepo` or `hexagonal`. See
[all rules and levels](docs/arc42/08-concepts/modules.md).

## Use it from the command line

The checks need no agent, so they also run in a terminal or in CI. Put `~/.local/share/archagent/bin` on your `PATH`
first:

```sh
archagent check run                                      # your uncommitted and branch work against its base
archagent --no-daemon check run origin/main...HEAD       # a branch in CI, without the daemon
archagent view show src/domain/order.ts                  # the rules for one path
archagent claim list                                     # what other sessions are working on
```

`check run` exits 1 when an enforced finding is new or worse. Add `--json` for output that scripts can read. See the
[CLI reference](docs/arc42/08-concepts/cli.md).

## What it supports

- **Languages:** TypeScript, Rust and Markdown.
- **Agents:** Claude Code, through the plugin. Any other agent can call the CLI.
- **Platforms:** macOS and Linux, in a git repository.

archagent is at 0.5 and still changing. Shell edits are checked when the agent finishes, not before they are written. The
other limits are in [known gaps](docs/roadmap/gaps.md).

## Learn more

- [The Claude Code plugin](plugin/README.md): the card, the `/archagent` pane and install options
- [Sessions and claims](docs/arc42/08-concepts/sessions-and-claims.md): how parallel agents stay out of each other's way
- [Architecture](docs/arc42/README.md) and [decision records](docs/adr/README.md): how it is built, and why
- [Roadmap](docs/roadmap/README.md): what is done and what comes next
