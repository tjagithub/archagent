# 2. Enforce through tooling, not agent instructions

- Status: accepted
- Date: 2026-12-08

> In the context of keeping coding agents to domain-first architecture, facing agents that ignore or work around instructions, we decided for a deterministic engine reached through standard surfaces, and neglected prompt and markdown rules, hook scripts and LLM reviewers, to achieve reproducible enforcement, accepting that fuzzy checks can only be optional modules.

## Context

Rules in prompts, markdown and hook scripts depend on the agent reading and following them. Agents ignore or work around them.

## Decision

All rules live in a deterministic engine. The same code always gives the same result. The core contains no LLM.
Agents reach the engine through standard surfaces (LSP, CLI, event stream, MCP).
A harness hook is one more surface when it only passes engine results on (`archagent hook claude`). A hook script that
holds a rule of its own stays rejected.

## Consequences

- Results are reproducible in CI.
- Fuzzy checks (for example embedding similarity) can only be optional modules.

## Alternatives considered

- Prompt and markdown rules: not enforceable.
- LLM reviewer in the loop: not deterministic, costly.
