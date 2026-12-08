# 11. Modules with levels

- Status: accepted
- Date: 2026-12-08

> In the context of legacy repositories, facing checks that cannot all pass at once, we decided for modules with off, observe, warn and enforce levels, and neglected all-or-nothing checks, to achieve gradual adoption, accepting dependency resolution between modules.

## Context

Legacy code cannot pass every check. Projects want to adopt checks one at a time.

## Decision

Every axis, signature, rule, extractor and surface is a module with a level: `off`, `observe`, `warn` or `enforce`.
Modules declare dependencies. Built-in modules are Cargo features. External modules speak JSON-RPC. WASM comes later.

## Consequences

- `observe` builds data and a baseline without messages.
- A disabled dependency disables its dependants, with one notice.
