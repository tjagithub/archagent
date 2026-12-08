# Sessions and claims

- A session registers with an ID, an optional parent ID (subagents) and a worktree.
- Attribution order: worktree, then the client or LSP identity, then claims.
- Claims reserve graph scope: a bounded context, a module or a SKOS concept. archagent owns claims.
