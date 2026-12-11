# archagent mod

Shows the architecture state of a Claude Code session while it works:

- a card at the right edge above the prompt, as in statuspane: a status, the rules, each worktree with its changed
  files and findings, the first new findings and the claims. `▾ hide` folds it to one button; under 70 columns it hides
- `/archagent`: a pane with the rules, worktrees, new findings and claims
- a toast when an edit brings a new finding

It needs Claude Code 2.1.287 or later, `cargo`, and an `archagent.toml` in the repository. It brings the hooks that
refuse edits and check each turn; remove any `archagent hook claude` hooks from `.claude/settings.json`, or each event
runs twice. `bin/archagent` builds archagent once from `main` of the checkout that holds this folder, in a clone of its own (a
minute or two, log in `~/.local/share/archagent/build.log`), and the daemon rebuilds it when `main` moves. What the
checkout has checked out or not committed does not count. Load the
plugin in place (`--plugin-dir`, or a marketplace added from a local path): a cached copy needs `ARCHAGENT_SOURCE` set
to the checkout (`docs/arc42/08-concepts/cli.md`, Bootstrap and self-update).

Try it: `claude --plugin-dir <this folder>`. Check it: `claude plugin validate <this folder>`, and `claude plugin test` in
this folder.
