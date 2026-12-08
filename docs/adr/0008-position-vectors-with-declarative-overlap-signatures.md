# 8. Position vectors with declarative overlap signatures

- Status: accepted
- Date: 2026-12-08

> In the context of agents that add definitions, facing redefinition, shadowing and duplication, we decided for position vectors on extendable axes with declarative signatures, and neglected one hard-coded rule per pattern, to achieve diagnoses that name the overlapping and differing axes, accepting tuning of similarity weights and thresholds.

## Context

Agents create definitions that collide with existing ones: redefinition, shadowing, duplication under another name.

## Decision

Each definition has a position on extendable axes (name, scope, kind, concept, layer, value, shape, type). An axis is a trait.
Signatures in config name a pattern of same and different axes, for example `conflicting-truth`.
Candidate pairs come from indexes, not all pairs.

## Consequences

- New overlap patterns need config, not code.
- The diagnosis says which axes overlap and which differ.
