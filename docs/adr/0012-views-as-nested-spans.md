# 12. Views as nested spans

- Status: accepted
- Date: 2026-12-08

> In the context of path levels, feedback scope and subagent roll-ups, facing two meanings of "scope", we decided for nested views that behave like tracing spans, and neglected separate path-scope and feedback-scope settings, to achieve one concept with inheritance and roll-up, accepting a merge rule that must stay simple.

## Context

Path-based levels and feedback scope were two separate ideas called "scope".

## Decision

A view is a nested window over the code, like a tracing span. It has `base`, `paths`, `extent`, levels and a budget.
Static views come from `[[view]]` in committed config. Runtime views open per session or task.
Settings merge root to leaf. Only committed views can lower a level. Closing a view sends a summary to its parent.

## Consequences

- One concept covers path levels, feedback scope and subagent roll-ups.
- Agents cannot relax rules from a runtime view.
