# 1. Record architecture decisions

- Status: accepted
- Date: 2026-12-08

> In the context of a design that changes often, facing the loss of the reasons behind each choice, we decided for ADRs headed by Y-statements, a decision log, and arc42 with C4 diagrams for the current design, and neglected a single design document, to achieve a current description and a traceable history, accepting that a changed decision needs a new ADR and an update to the arc42 sections.

## Context

The design changes often. One design document cannot show why each choice was made.

## Decision

Record each significant decision as an ADR in `docs/adr/`, headed by a Y-statement.
List every decision in the decision log (`docs/adr/README.md`). Record small decisions there only.
Describe the current design in arc42 sections (`docs/arc42/`), with C4 diagrams in Mermaid.
ADRs are not edited after acceptance. A new ADR supersedes an old one.

## Consequences

- arc42 says what the system is. ADRs say why.
- A changed decision needs a new ADR and an update to the arc42 sections.
- Mermaid C4 renders on GitHub with no extra tooling.

## Alternatives considered

- One design document: grew past 300 lines, no history of reasons.
- Structurizr DSL for C4: better model, but needs tooling to render.
