# Sessions and claims

- A session registers with an ID, an optional parent ID (subagents) and a worktree.
- It keeps the commit it began at (`start_commit`). `findings next` for a session compares from there once its work is on
  the target branch.
- Attribution order: worktree, then the client or LSP identity, then claims.
- IDs are short and nested: top-level sessions count up (`1`, `2`); a subagent extends its parent (`1.1`, `1.1.1`).
- `session register` prints the ID. Export it as `ARCHAGENT_SESSION`; a later `register` uses it as the parent,
  and `session end` as the default ID.
- `--client <key>` takes a stable key from the agent, such as its own session ID. Registering the same key again
  returns the same session and reopens it, so a hook can register on every start.
- Ending a session ends its open subagent sessions first.
- Agents register themselves: any CLI call that connects to the daemon registers the caller when the harness
  says who it is (`CLAUDE_CODE_SESSION_ID` and `CLAUDE_PID`, or `CODEX_THREAD_ID` and the nearest `codex`
  process). The client key is `<harness>:<id>`; the call is skipped when `ARCHAGENT_SESSION` is set.
- A session with a PID records the process start time. The kernel tells the daemon when one exits; it then ends the sessions of
  exited processes with the reason `process_exited`; a reused PID does not count, since its start time differs.
- A subagent shares its parent's process, so `register --parent` takes the PID but not the client key.
- Sessions live in `<common>/archagent/store.redb` and survive daemon restarts. They need the daemon:
  `--no-daemon` refuses `session` commands.
- Claims reserve graph scope: a bounded context, a module or a SKOS concept. archagent owns claims.

**Claims as built (milestone 3):** a scope is `context:<name>`, `layer:<name>`, `symbol:<path>#<name>`
(milestone 5), `lines:<path>:<first>-<last>` or a path glob. Concepts do not exist yet.

- `context:shipping` names a `[[context]]` block. `context:packages/core` names a package or crate directory, and
  `context:/` the root one. A file belongs to one context (see [Vectors](vectors.md)), so a claim on an outer context
  leaves out the files of a nested one. An unknown name is an error.
- `claim acquire <scope>` resolves the scope on the worktree's source files now.
  It fails, exit 1, when another session's live claim covers one of the same files. `--force` claims anyway.
- A session and its ancestors and subagents never conflict with each other.
- `check run` and `findings next` add one `claim` notice per claim of another session that covers files the change
  touches, deleted files included. A notice never fails a check. It covers the worktree, staged and `HEAD` sides, not
  a revision that the caller names, and only the files inside the view.
- For a symbol claim the notice looks closer:
  - It names the file when the change falls in the symbol's lines, not when it touches another symbol of the file.
  - Else it names the touched files that use the symbol: they import its file, directly or through files that re-export
    it, and a line that is new in them names it. A member counts after `.` or `::`, a constructor by its class.
  - A use counts only when the claim was made in another worktree. A merge can be clean there and still break the code.
- The caller is `ARCHAGENT_SESSION`, else the agent's session, else the view's. Without one, claims made in the same
  worktree count as the caller's own. When two sessions share a worktree, the notice says that the edit may be the
  claimant's: changes are not attributed inside a worktree.
- Pushed events and `--no-daemon` checks do not report claims.
- A `lines:` claim counts the lines of the file as HEAD had it when the claim was made, and stores that blob's ID. A
  diff of the blob and a worktree's file places the lines there. It is for files no adapter reads; source takes
  `symbol:`. `claim acquire` refuses a file that HEAD lacks. Files the rules do not read, such as Markdown, get no notice.
- A claim lapses when it is released or its session ends. `claim list --all` still shows it, marked `released` or `session ended`.
- Limits: overlap is on files that exist, so two globs on a new directory do not conflict.
  A use is found by name, not by type: `x.stop()` counts for `Plan.stop` when the file imports `Plan`'s file, and a
  call through a renamed import does not. Claims on contexts, layers and globs give no notice about uses.

**Claims between sessions (milestone 5, ADR 18, steps 1 to 3):** the hook makes and checks claims.

- A session keeps its Claude Code title (`session_title` on `SessionStart` and `UserPromptSubmit`) and the
  worktrees it edits in.
- A message to an agent names the other session as `SendMessage` takes it, read when the message is made: the
  `name` in `~/.claude/sessions/<pid>.json` (or `$CLAUDE_CONFIG_DIR`), else the last title in the last 64 KiB of
  its transcript, else the reported title. A subagent is reached through its top session. These files are no
  documented interface. archagent renames no session.
- An edit (`PreToolUse` on `Edit` and `Write`) claims the symbols it changes or creates, `symbol:<path>#<name>`, with
  the reason `first edit: <path>`. Symbols that a claim of the session, or one shared with it, covers are left out.
  - Each changed block of the file counts apart, here and in a check; what lies between two blocks is not changed.
  - The innermost symbol counts: `Plan.stop`, not `Plan`. A method added to a class claims the method only.
  - A file no adapter reads (Markdown, TOML) is claimed by `lines:`, the committed lines that the change replaces.
    Inserted text claims the place it went to (`12-11`: before line 12).
  - A new or binary file, and one HEAD lacks that the rules do not read, is claimed whole, by its path.
  - A line outside every symbol, such as an import, claims nothing.
  - A wider scope, such as a context before a large change, needs `claim acquire`.
- A symbol claim covers the lines of the definition in the file as it is before the edit, wherever they moved. A claim
  on a type covers its members.
- Ignored files claim nothing. `archagent.toml` is asked about on its own terms.
- An edit that another session's live claim covers gets `[claims] on_conflict`:
  - `ask` (the default): a permission prompt that names the claim, its session (ID and title), its reason, its age
    and its worktree. A run without a user refuses it.
  - `deny`: refused with the same facts and the way to agree: `ListAgents` finds the other session by its name,
    `SendMessage` asks it, and the holder can release its claim.
- An allowed edit shows when the file holds the asked text at the session's next hook event. The claim is then
  shared with the session (`shared` in `claim list`), so the prompt does not come back, and the session claims
  nothing there itself. A file with other text drops the question; one still unchanged keeps it.
- The holder is told once: a line for the agent at its next `UserPromptSubmit` or `PreToolUse`, and a toast on the
  card, which lists the sharers after the owner.
- Limits: in one worktree, text that two sessions insert at the same place cannot be told apart: a change of it asks
  each of them about the other. The asked edits live in the daemon's memory, so a restart forgets them and the next edit asks again. Two
  sessions whose edits of one symbol come at the same moment can both claim it.

**The trial merge (milestone 5, ADR 18, step 4):** sessions in different worktrees stay mergeable.

- Before an edit, the daemon merges three texts in memory: the file at the merge base of the two branches, this
  worktree's file with the edit, and the other worktree's file on disk. Nothing is written to either worktree.
- The other worktrees are those where an open session works, without the session's own ancestors and subagents.
  Two sessions in one worktree never merge; only their claims apply.
- A clash is refused. The text names the other session and its worktree, shows both sides, and gives the ways on: other
  lines, the same lines, or an agreement through `ListAgents` and `SendMessage`. It comes after the rules and before
  the question about a claim, and `on_conflict` does not change it.
- An open session counts even when it is idle, with its uncommitted work. The user's line for a refused edit names
  `archagent session end <ID>`, which takes it out; the agent's text does not.
- Only a session whose change is in the file is named: the file differs there from what it was when the session
  began. A session that claims the file comes first.
- An edit is refused only for a clash it adds, so a file that clashes already can be resolved in steps.
- At the end of a turn (`Stop`) every file the session's work changed is merged the same way, which finds changes made
  through the shell. Each clash goes back to the agent once, and the user sees one line per file.
- The merge finds a conflict when `git merge-file` does with the histogram algorithm. Where lines repeat, the lines
  shown can be cut elsewhere than git cuts them. It reads `.gitattributes`. Line endings do not count. A binary file that both sides changed is a clash without lines.
- Limits: a file that one side deleted or renamed is not compared. A file with a merge driver that git is configured to
  run counts as merged, as the driver is not run here. The clashes sent live in the daemon's memory, so a restart
  sends them again. An error of the merge lets the edit through, with a line in the daemon's log.

