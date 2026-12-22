# archagent mod

Shows the architecture state of a Claude Code session while it works:

- a card at the right edge above the prompt, as in statuspane: a status, the rules, each worktree with its changed
  files and findings, the first new findings and the claims. `▾ hide` folds it to one button; under 70 columns it hides
- `/archagent`: brings a hidden card back; with the card shown, a pane with the rules, worktrees, new findings and
  claims (Esc closes it)
- a toast when an edit brings a new finding, or when the user lets another session edit in a claim of this one
- `/archagent:init`: Claude proposes the first `archagent.toml`, explains it and writes it once you agree

It needs Claude Code 2.1.287 or later, `cargo`, and an `archagent.toml` in the repository. It brings the hooks that
refuse edits and check each turn; remove any `archagent hook claude` hooks from `.claude/settings.json`, or each event
runs twice. `bin/archagent` downloads the latest release once (with `gh`; the repository is private) into
`~/.local/share/archagent`, and the daemon looks for a newer release once a day; `archagent update check` looks now. Set `ARCHAGENT_SOURCE` to a checkout
or a git URL to build its `main` instead, in a clone of its own (a minute or two, log in `build.log` there); the daemon
then rebuilds when `main` moves. Without `gh` or a release, it builds `main` of the checkout around this folder
(`docs/arc42/08-concepts/cli.md`, Bootstrap and self-update).

Install it in place from a checkout: `claude plugin marketplace add <checkout>`, then
`claude plugin install archagent@archagent`. Try it: `claude --plugin-dir <this folder>`. Check it: `claude plugin validate <this folder>`, and `claude plugin test` in
this folder.
