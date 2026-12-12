# Milestone 2e: Claude Code hooks

Status: done

- `hook claude`: an introduction at session start, refusal of an edit that breaks a layer, one check when the agent stops.
- `edit.check`: judges the text a file would have, before it is written.
- Import rules `enforce` by default. Changes to `archagent.toml` go to the user, by hash.
- `findings.hidden`: what a changed `archagent.toml` lets pass and the rules of the base refuse.
- `session watch` and the mod in `plugin/`: a live state card above the prompt, the `/archagent` pane, toasts.
