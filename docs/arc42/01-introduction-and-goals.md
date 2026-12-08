# 1. Introduction and goals

archagent is a deterministic daemon that keeps coding agents on domain-first architecture.
It sees the whole repository, every worktree and every agent session.
Agents ask it questions and get scoped, budgeted findings about their own change.

## Requirements overview

- Enforce layer, boundary and purity rules on a code graph.
- Measure complexity with `cccc` and run external linters behind one diagnostic format.
- Detect overlapping definitions (redefinition, shadowing, duplication) with position vectors.
- Warn when code heads toward a poor quality vector or an anti-pattern archetype.
- Check names against a SKOS domain vocabulary.
- Track sessions, subagents, claims and worktrees, and warn on overlap between them.
- Compare any two snapshots: `base`, `head`, `staged`, `worktree` or any commit.

## Quality goals

| Priority | Goal | Meaning |
|---|---|---|
| 1 | Determinism | The same snapshot and config give the same findings. |
| 2 | Low noise | An agent gets a few relevant findings at a time, about its own change. |
| 3 | Low latency | Findings arrive while the agent is still on the same task. |
| 4 | Adoptability | A legacy repository can turn on checks one at a time. |
| 5 | Tamper resistance | An agent cannot relax rules from inside its session. |

Measurable scenarios are in [section 10](10-quality-requirements.md).

## Stakeholders

| Stakeholder | Expectation |
|---|---|
| Coding agents and subagents | Clear, actionable findings about their own work. Answers to placement and naming questions. |
| Developers | Architecture that holds without reviewing every agent change. Config they control. |
| Orchestrators of many agents | Overlap, conflict and merge-order warnings across sessions and worktrees. |
| Reviewers and CI | The same checks as local, with no daemon. |
