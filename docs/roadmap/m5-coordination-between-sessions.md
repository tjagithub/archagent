# Milestone 5: coordination between sessions

Status: in progress, ADR 18; steps 1 and 2 built. Built before milestone 4.

1. Built: sessions store their Claude title and worktrees; the first edit in a context claims it.
2. Built: conflicts, `[claims] on_conflict = "ask" | "deny"`, naming the other session; a notice to the holder
   (`docs/arc42/08-concepts/sessions-and-claims.md`). Opt-in auto-naming via `sessionTitle`
   moves to milestone 6 (`[sessions] auto_name` in the user file).
3. End lines for definitions and members; `symbol:` claims; `lines:` claims for other files.
4. The trial merge in `edit.check` and at the stop (gix blob merge, checked against `git merge-file`).
5. A notice when a change uses a symbol another session changes (overlap through imports).
