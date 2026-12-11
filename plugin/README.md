# archagent mod

Shows the architecture state of a Claude Code session while it works:

- a card at the right edge above the prompt, as in statuspane: a status, the rules, each worktree with its changed
  files and findings, the first new findings and the claims. `▾ hide` folds it to one button; under 70 columns it hides
- `/archagent`: a pane with the rules, worktrees, new findings and claims
- a toast when an edit brings a new finding

It needs Claude Code 2.1.287 or later, `archagent` on the `PATH`, and an `archagent.toml` in the repository. Without
them it shows nothing. It only displays: the hooks in `.claude/settings.json` refuse edits and check each turn, and they
tell the daemon when a session ends, so set them up first (`docs/arc42/08-concepts/cli.md`).

Try it: `claude --plugin-dir <this folder>`. Check it: `claude plugin validate <this folder>`, and `claude plugin test` in
this folder.
