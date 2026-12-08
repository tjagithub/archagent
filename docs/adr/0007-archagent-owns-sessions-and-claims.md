# 7. archagent owns sessions and claims

- Status: accepted
- Date: 2026-12-08

> In the context of agents and subagents that share a repository, facing path-only claims that miss graph scope, we decided for sessions and graph-scoped claims owned by archagent, and neglected reusing jouet claims, to achieve claims on contexts, modules and concepts, accepting possible overlap with jouet.

## Context

`jouet` has path-based claims. archagent needs claims on graph scope (contexts, modules, SKOS concepts).

## Decision

archagent owns session registration and claims. Sessions have parent IDs, so subagents form a tree.
Attribution order: worktree, then client identity, then claims.

## Consequences

- Claims and overlap warnings use the code graph.
- Possible duplication with jouet claims. Integration is an open question.
