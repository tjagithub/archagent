# 13. Default extent is base plus change, with budgeted delivery

- Status: accepted
- Date: 2026-12-08

> In the context of pushing findings to agents, facing thousands of findings that overwhelm an agent, we decided for the change extent with a budget of 3 ranked, grouped items, and neglected pushing every finding, to achieve piecemeal fixes, accepting that pre-existing debt is visible only on request.

## Context

Thousands of findings at once overwhelm an agent.

## Decision

The default extent is `change`: findings the change introduced or made worse. `touched` and `global` are opt-in and never pushed.
At most 3 items per message, ranked, grouped by signature, deduplicated and sent on quiescence. The rest wait behind `findings next`.
Every finding shows original → changed values and a status.

## Consequences

- Agents fix issues piecemeal.
- The global view stays available on request.
- Improvements are reported and tighten the baseline on merge.
