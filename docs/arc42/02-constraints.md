# 2. Constraints

| Constraint | Reason |
|---|---|
| Rust, one binary | [ADR 3](../adr/0003-pure-rust-single-binary.md) |
| No LLM or network access in the core | [ADR 2](../adr/0002-enforce-through-tooling-not-agent-instructions.md) |
| Git repository required | Worktrees, the index and commits are the snapshot sources. |
| macOS and Linux first | The daemon uses Unix sockets. Windows named pipes come later. |
| Config and vocabulary are committed | Only committed config can lower a level ([ADR 12](../adr/0012-views-as-nested-spans.md)). |
| CI runs without the daemon | `--no-daemon` runs the engine in-process. |
