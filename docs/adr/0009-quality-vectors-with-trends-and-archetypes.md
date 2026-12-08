# 9. Quality vectors with trends and archetypes

- Status: accepted
- Date: 2026-12-08

> In the context of code that degrades during a session, facing thresholds that fire only after the damage, we decided for quality vectors with trend and archetype warnings, and neglected threshold-only checks, to achieve early, specific warnings, accepting some false trend warnings during refactors.

## Context

Thresholds alone fire only after the damage. Agents need a warning while code is getting worse.

## Decision

Each node has a quality vector (complexity, coupling, cohesion, boundaries, vocabulary, duplication, abstraction balance, size, test proximity), each axis 0–1.
Warn when an axis crosses its budget, when the trend will cross it within *k* edits, or when a vector is close to an anti-pattern archetype.

## Consequences

- Agents get early, specific warnings.
- One bad step during a refactor does not trigger a trend warning.
