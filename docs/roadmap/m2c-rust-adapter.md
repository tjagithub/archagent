# Milestone 2c: Rust adapter

Status: done

- `lang-rust`: syn facts (items, `use` trees, qualified paths), cccc-rs complexity, crate names from Cargo manifests.
- Fact types moved to `core::facts`; the engine picks the adapter by file name.
- Rust paths resolve to module files through `crate`, `self`, `super` and workspace crate names.
- `archagent.toml` at the root checks archagent itself: crate layers, and a protocol that does not know the daemon.
- `cycles` rule: strongly connected file groups, shortest loop as evidence, group size as the metric. Enforced here.
