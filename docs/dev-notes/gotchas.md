# Tooling gotchas

Surprises in the tools around archagent (jouet, git, the REPL). Add one when it costs time twice.

- jouet hooks deny `git add .` and `git add -A` (name the paths), `git stash`, and piping build output to
  `head`/`tail`/`rg`. Commit with `jouet commit <paths> --message`.
- In the REPL, do not name a variable `log`: it shadows the logging helper.
- `git clone --local` from `/Volumes/disk` to `$TMPDIR` fails (cross-device hard links): use `--no-hardlinks`.
- A guardrail refuses any `--force` flag (`git worktree remove --force` too). Restore the files, then remove.
