# Milestone 5: coordination between sessions

Status: proposed, ADR 18. Built before milestone 4.

1. Sessions store their Claude title and worktrees; the first edit in a context claims it.
2. Conflicts: `[claims] on_conflict = "ask" | "deny"`, naming the other session; a notice to the holder.
3. End lines for definitions and members; `symbol:` claims; `lines:` claims for other files.
4. The trial merge in `edit.check` and at the stop (gix blob merge, checked against `git merge-file`).
5. A notice when a change uses a symbol another session changes (overlap through imports).
