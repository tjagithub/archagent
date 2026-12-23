# 3. Context and scope

## System context (C4 level 1)

```mermaid
C4Context
  title archagent: system context
  Person(dev, "Developer", "Writes config and vocabulary, reviews changes")
  System_Ext(agent, "Coding agents", "Claude Code, Codex, subagents")
  System(aa, "archagent", "Deterministic architecture daemon")
  System_Ext(git, "Git repository", "Commits, index, worktrees")
  System_Ext(lint, "External linters", "biome, clippy, golangci-lint")
  System_Ext(editor, "Editors", "LSP clients")
  System_Ext(ci, "CI", "Runs checks on pull requests")
  Rel(agent, aa, "Sessions, queries, events", "CLI, LSP, MCP")
  Rel(dev, aa, "Config, vocabulary, global view", "CLI")
  Rel(editor, aa, "Diagnostics, hover, renames", "LSP")
  Rel(aa, git, "Reads trees, index, worktrees", "gix, fs events")
  Rel(aa, lint, "Runs and normalises", "subprocess")
  Rel(ci, aa, "check base...head", "--no-daemon")
```

## Scope

| In scope | Out of scope |
|---|---|
| Architecture, complexity, vocabulary and overlap checks | Formatting and style (external linters own these) |
| Coordination signals between agents: claims, overlap, merge order | Running or scheduling agents |
| Comparisons between git snapshots | Building or testing the code |
| Offering safe fixes and renames, applied only on request | Changing code unasked, or rewriting it with a model |
