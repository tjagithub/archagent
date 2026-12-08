# 4. Solution strategy


- **Deterministic.** The same code gives the same result. No model in the core.
- **Tooling, not instructions.** Rules are enforced by the engine and its surfaces, never by agent prose.
- **Modular.** Every axis, signature, rule, extractor and surface can be turned off per view.
- **Scoped feedback.** An agent hears about its own view (base + change), a few items at a time.
- **Ratchet.** Existing debt goes in a baseline. Only new or worse findings fail. Limits only tighten.

| Goal | Approach | ADR |
|---|---|---|
| Determinism | Rules in an engine, no model in the core | [2](../adr/0002-enforce-through-tooling-not-agent-instructions.md) |
| Low latency | Warm daemon, blob-ID cache, worktree overlays | [4](../adr/0004-one-daemon-per-repository.md), [5](../adr/0005-worktree-aware-index-with-a-blob-id-cache.md) |
| Low noise | Views, `change` extent, budgeted delivery | [12](../adr/0012-views-as-nested-spans.md), [13](../adr/0013-default-extent-is-base-plus-change-with-budgeted-delivery.md) |
| Adoptability | Modules with levels, baseline ratchet | [11](../adr/0011-modules-with-levels.md) |
| Tamper resistance | Only committed views lower levels | [12](../adr/0012-views-as-nested-spans.md) |
| One model for many checks | Position and quality vectors | [8](../adr/0008-position-vectors-with-declarative-overlap-signatures.md), [9](../adr/0009-quality-vectors-with-trends-and-archetypes.md) |
