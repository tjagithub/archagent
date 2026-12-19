# Milestone 5: coordination between sessions

Status: in progress, ADR 18; steps 1, 2, 4 and 5 and the symbol claims of step 3 built. Built before milestone 4.

1. Built: sessions store their Claude title and worktrees; an edit claims what it changes (step 3).
2. Built: conflicts, `[claims] on_conflict = "ask" | "deny"`, naming the other session; a notice to the holder
   (`docs/arc42/08-concepts/sessions-and-claims.md`). Opt-in auto-naming via `sessionTitle`
   moves to milestone 6 (`[sessions] auto_name` in the user file).
3. Built: end lines for definitions and members; `symbol:` claims, which each edit makes for the symbols it changes.
   Open: `lines:` claims for files no adapter reads, which are claimed whole until then.
   Plan: the numbers are lines of the committed file, and the claim stores its blob ID. A diff places them in any worktree.
4. Built: the trial merge before an edit and at the stop (gix blob merge, checked against `git merge-file`).
5. Built: a notice when a change uses a symbol another session changes (overlap through imports).
