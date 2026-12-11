# 6. Runtime view

## Agent edit → finding

```mermaid
sequenceDiagram
  participant Ag as Agent (session 7)
  participant FS as Worktree
  participant D as Daemon
  participant C as events watch / LSP
  Ag->>FS: write src/billing/invoice.ts
  FS-->>D: fs event (debounced)
  D->>D: hash blob, parse if new, update overlay
  D->>D: rules and vectors on changed nodes and their dependants
  D->>D: compare base → worktree, keep change extent of view 7
  D->>D: wait for quiescence, rank, group, budget 3
  D-->>C: findings.changed (3 items, 4 more)
  C-->>Ag: cognitive 8 → 14 (budget 10), conflicting-truth FOOBAR
  Ag->>D: findings next
```

## Claude Code hooks

```mermaid
sequenceDiagram
  participant U as User
  participant CC as Claude Code
  participant H as archagent hook claude
  participant D as Daemon
  CC->>H: SessionStart
  H->>D: session.register (keeps HEAD as the session's first commit)
  H->>D: session.enter (marks older findings in this worktree as sent)
  H-->>CC: layers, rules, how findings arrive
  H-->>U: how many layers and rules
  CC->>H: PreToolUse (Edit or Write)
  H->>D: edit.check (path, proposed text)
  D->>D: the first edit in another worktree: session.enter there
  D->>D: layers and package-paths, with and without the edit
  H-->>CC: nothing, or deny with the fix
  CC->>H: PreToolUse on archagent.toml
  H-->>U: ask (old SHA8 → new SHA8)
  CC->>H: Stop
  H->>D: session.show (the worktrees it works in; the next steps run for each)
  H->>D: findings.hidden (base → worktree under the base's archagent.toml; null when it is the same)
  H->>D: findings.next (base → worktree, every rule)
  Note over D: base: merge-base with main, or the session's first commit when its work is on main
  H-->>CC: nothing, or block with the findings not sent yet
  H-->>U: one line per worktree whose files changed since the last stop
```

## Pre-commit

```mermaid
sequenceDiagram
  participant G as git hook
  participant CLI as archagent check run staged
  participant D as Daemon
  G->>CLI: pre-commit
  CLI->>D: check (staged vs head, extent change)
  D->>D: read .git/index, overlay staged blobs
  D-->>CLI: findings with status
  CLI-->>G: exit 1 on enforce-level new or worsened findings
```

## Subagent view closes

```mermaid
sequenceDiagram
  participant P as Parent (view 7)
  participant S as Subagent (view 7.2)
  participant D as Daemon
  S->>D: view open (paths src/billing/**)
  S->>D: edits, findings in view 7.2 only
  S->>D: view close
  D-->>P: view.closed: 2 resolved, 1 new conflicting-truth, cohesion 0.64 → 0.70
```

## Semantic conflict across worktrees

```mermaid
sequenceDiagram
  participant A as Worktree A
  participant B as Worktree B
  participant D as Daemon
  A->>D: changes InvoicePort signature
  D->>D: graph impact across worktree overlays
  D-->>B: InvoicePort changed in A; you add a caller
  D-->>A: worktree B depends on InvoicePort
  Note over D: merge order: A before B
```
