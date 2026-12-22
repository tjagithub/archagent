# 18. Sessions coordinate through named claims, symbol claims and a trial merge

- Status: accepted (milestone 5 built)
- Date: 2026-12-12

> In the context of several agent sessions that change the same repository, often the same file, facing claims nobody makes, conflicts found only at merge time, and agents that cannot tell who holds a scope, we decided for claims made on the first edit, conflicts that name the other session and go to the user or to the agents, claims on symbols that follow the code, and a trial merge against the other sessions' worktrees before each edit, and neglected line-range reservations and an archagent message channel, to achieve two sessions that each own a method of one file and still merge cleanly, accepting symbol spans in the language facts, a blob merge in the daemon, and semantic conflicts that a clean merge does not show.

## Context

- Claims exist (ADR 7), but only `claim acquire` makes them, and nothing tells an agent to run it. So there are none.
- Claude Code passes `session_id` to every hook, and `session_title` to `SessionStart` and `UserPromptSubmit` when
  the session has a custom name. A hook can set the title (`sessionTitle`). `ListAgents` and `SendMessage`
  (v2.1.224) deliver messages between sessions on one machine, addressed by name; the listing shows each session's
  directory. A `PreToolUse` `ask` decision goes to the user's permission prompt, in auto mode too; a `-p` run
  cannot answer it, so it is refused.
- Git reports a conflict when two changes touch the same or adjacent lines. Two agents that each add one import in
  the same place conflict, though neither touched the other's line.
- Line numbers move with each edit above them. A reservation of lines 40 to 80 means other code after the next edit.

## Decision

### Who holds a scope

- A session stores its Claude session ID, its title (refreshed on each prompt, for `/rename`), its process and its
  worktrees. A message names it by Claude Code's own name for it; archagent names no session (changed 2026-12-22).
- The first edit of a session in a context claims that context (the innermost one) for the session.
  `claim acquire` stays for a wider scope, before a large change. Changed on 2026-12-18: an edit claims only the
  symbols it changes (decision log).

### A conflict

- An edit into a scope another live session holds is a conflict. `[claims] on_conflict` decides:
  - `ask` (default): the user's permission prompt names the scope, the other session (title, archagent ID,
    worktree, since when, reason) and the edit. An edit that goes ahead marks the scope as shared by the user for
    this session, so the prompt does not repeat.
  - `deny`: the agent gets the same facts and the way to agree: `ListAgents`, then `SendMessage` to the holder,
    then a release or narrower claims.
- The holder hears of it: a line at its next hook call and a toast on its card.
- archagent carries no messages itself: the harness has a channel, with its own permission and delivery rules.

### Claims on symbols

- `symbol:<path>#<name>` claims one definition; `<Type>.<method>` one member. The language facts gain the end line
  of each definition and of each member with a body, so a claim covers the code wherever it moves.
- A symbol a session creates is its own. Two sessions can each claim one method of the same type or file.
- `lines:<path>:<a>-<b>` is the fallback for files no adapter reads, mapped through the holder's diff after each
  edit. Built 2026-12-19 on the committed file and its blob ID (decision log). Markdown sections use their heading once `lang-md` exists (ADR 17).

### A trial merge before each edit

- For a file that another live session has also changed, `edit.check` merges three texts in memory: the common
  base, this session's text with the edit, and the other worktree's text. A conflict refuses the edit and shows the
  lines that clash and whose they are. The check runs both ways, so two hooked sessions stay mergeable at each step.
- The merge uses gix's blob merge (feature `merge`), checked against `git merge-file` on fixtures first.
- The stop runs the same merge over every changed file, for edits made through the shell.

## Consequences

- Agents can split one file by method and agree on it in messages; archagent holds them to what they claimed.
- Claims appear by themselves, so the claim notices of `check run` and `findings next` start to matter.
- A clean merge can still break the build: B renames what A's new code calls. A notice when a change uses a symbol
  another session changes covers the uses that imports show (decision log, 2026-12-19).
- Two sessions in one worktree never merge; only their claims apply.
- The daemon reads other worktrees' text on each edit to a shared file; the blob cache keeps that cheap.
