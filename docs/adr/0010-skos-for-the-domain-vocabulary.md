# 10. SKOS for the domain vocabulary

- Status: accepted
- Date: 2026-12-08

> In the context of a ubiquitous language per bounded context, facing ad hoc glossaries, we decided for SKOS in Turtle or JSON-LD, and neglected a custom glossary format, to achieve standard vocabulary tools and concept nodes in the graph, accepting RDF parsing and a learning curve.

## Context

A ubiquitous language needs preferred terms, aliases, deprecated terms, definitions and mappings between contexts.

## Decision

Use SKOS (Turtle or JSON-LD) as the vocabulary format. One `skos:ConceptScheme` per bounded context.
`altLabel` and `hiddenLabel` in identifiers are errors. `exactMatch` and `closeMatch` form the context map.

## Consequences

- Standard vocabulary tools can edit the vocabulary.
- Concepts become graph nodes, so naming and boundary checks are graph queries.
- Strict naming applies only to domain and application layers.
