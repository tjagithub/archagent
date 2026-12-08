# Decision log

Every decision, newest last. Significant decisions have an ADR. Small ones are recorded here only.

## ADRs

| # | Date | Status | Y-statement |
|---|---|---|---|
| [0001](0001-record-architecture-decisions.md) | 2026-12-08 | accepted | In the context of a design that changes often, facing the loss of the reasons behind each choice, we decided for ADRs headed by Y-statements, a decision log, and arc42 with C4 diagrams for the current design, and neglected a single design document, to achieve a current description and a traceable history, accepting that a changed decision needs a new ADR and an update to the arc42 sections. |
| [0002](0002-enforce-through-tooling-not-agent-instructions.md) | 2026-12-08 | accepted | In the context of keeping coding agents to domain-first architecture, facing agents that ignore or work around instructions, we decided for a deterministic engine reached through standard surfaces, and neglected prompt and markdown rules, hook scripts and LLM reviewers, to achieve reproducible enforcement, accepting that fuzzy checks can only be optional modules. |
| [0003](0003-pure-rust-single-binary.md) | 2026-12-08 | accepted | In the context of an engine that parses code, stores a graph and serves LSP and MCP, facing two runtimes and a process boundary, we decided for pure Rust in one binary, and neglected a TS frontend with a Rust backend, to achieve one build and in-process oxc and cccc, accepting that the core accepts Rust contributions only. |
| [0004](0004-one-daemon-per-repository.md) | 2026-12-08 | accepted | In the context of many agents and worktrees in one repository, facing slow re-indexing on every call, we decided for one daemon per git common dir, over JSON-RPC on a Unix socket, and neglected one-shot runs and one daemon per worktree, to achieve a warm, shared graph, accepting daemon lifecycle and version handling, and a separate in-process mode for CI. |
| [0005](0005-worktree-aware-index-with-a-blob-id-cache.md) | 2026-12-08 | accepted | In the context of agents in many worktrees, facing repeated parsing of mostly identical files, we decided for a blob-ID cache with worktree overlays, and neglected a separate index per worktree, to achieve one parse per blob and cross-worktree queries, accepting the complexity of overlay invalidation. |
| [0006](0006-snapshots-and-comparisons-use-git-diff-grammar.md) | 2026-12-08 | accepted | In the context of agents, pre-commit and CI that need different comparisons, facing ad hoc diff modes, we decided for blob-ID snapshots compared with git diff grammar, and neglected a custom range syntax, to achieve familiar ranges, staged checks and commit simulation, accepting a dependency on gix for trees, the index and in-memory merges. |
| [0007](0007-archagent-owns-sessions-and-claims.md) | 2026-12-08 | accepted | In the context of agents and subagents that share a repository, facing path-only claims that miss graph scope, we decided for sessions and graph-scoped claims owned by archagent, and neglected reusing jouet claims, to achieve claims on contexts, modules and concepts, accepting possible overlap with jouet. |
| [0008](0008-position-vectors-with-declarative-overlap-signatures.md) | 2026-12-08 | accepted | In the context of agents that add definitions, facing redefinition, shadowing and duplication, we decided for position vectors on extendable axes with declarative signatures, and neglected one hard-coded rule per pattern, to achieve diagnoses that name the overlapping and differing axes, accepting tuning of similarity weights and thresholds. |
| [0009](0009-quality-vectors-with-trends-and-archetypes.md) | 2026-12-08 | accepted | In the context of code that degrades during a session, facing thresholds that fire only after the damage, we decided for quality vectors with trend and archetype warnings, and neglected threshold-only checks, to achieve early, specific warnings, accepting some false trend warnings during refactors. |
| [0010](0010-skos-for-the-domain-vocabulary.md) | 2026-12-08 | accepted | In the context of a ubiquitous language per bounded context, facing ad hoc glossaries, we decided for SKOS in Turtle or JSON-LD, and neglected a custom glossary format, to achieve standard vocabulary tools and concept nodes in the graph, accepting RDF parsing and a learning curve. |
| [0011](0011-modules-with-levels.md) | 2026-12-08 | accepted | In the context of legacy repositories, facing checks that cannot all pass at once, we decided for modules with off, observe, warn and enforce levels, and neglected all-or-nothing checks, to achieve gradual adoption, accepting dependency resolution between modules. |
| [0012](0012-views-as-nested-spans.md) | 2026-12-08 | accepted | In the context of path levels, feedback scope and subagent roll-ups, facing two meanings of "scope", we decided for nested views that behave like tracing spans, and neglected separate path-scope and feedback-scope settings, to achieve one concept with inheritance and roll-up, accepting a merge rule that must stay simple. |
| [0013](0013-default-extent-is-base-plus-change-with-budgeted-delivery.md) | 2026-12-08 | accepted | In the context of pushing findings to agents, facing thousands of findings that overwhelm an agent, we decided for the change extent with a budget of 3 ranked, grouped items, and neglected pushing every finding, to achieve piecemeal fixes, accepting that pre-existing debt is visible only on request. |
| [0014](0014-cli-grammar-is-noun-verb.md) | 2026-12-08 | accepted | In the context of a CLI with many areas, facing a flat command list, we decided for noun verb grammar, and neglected flat subcommands, to achieve discoverable commands that map to protocol groups, accepting longer commands. |
| [0015](0015-bounded-mailboxes-and-a-worker-pool-not-a-broker.md) | 2026-12-08 | accepted | In the context of one daemon that serves many agents, facing bursts of checks, file events and slow subscribers that can exhaust threads, memory or the host, we decided for bounded mailboxes, a dispatcher and a fixed worker pool inside the daemon, with lock files for daemon start, and neglected an external message broker, to achieve load that stays bounded where it enters, accepting `BUSY` replies and dropped events that clients must handle. |

## Small decisions

| Date | Decision | Related |
|---|---|---|
| 2026-12-08 | Config blocks for path levels are named `[[view]]`, not `[[scope]]`. | ADR 12 |
| 2026-12-08 | Default message budget is 3 items (provisional). | ADR 13 |
| 2026-12-08 | First target languages are TS and Rust. | ADR 3 |
| 2026-12-08 | C4 diagrams use Mermaid, not Structurizr DSL, for now. | ADR 1 |
| 2026-12-08 | The project glossary is SKOS (`docs/arc42/glossary.ttl`); the markdown glossary is generated. | ADR 10 |
| 2026-12-08 | Milestone 1 runs the engine in-process, without the daemon. | ADR 4 |
| 2026-12-08 | Milestone 1 reads snapshots through the git CLI; gix replaces it later. | ADR 6 |
| 2026-12-08 | Import resolution is relative only, against the snapshot's files (`.js` → `.ts`, `/index`). | ADR 8 |
| 2026-12-08 | Overlap candidates are blocked by normalized name (or value), then scored on every axis. | ADR 8 |
| 2026-12-08 | All snapshots of one comparison use the current `archagent.toml`, so a policy change does not show as a code change. | ADR 6 |
| 2026-12-08 | The daemon uses std threads and newline-delimited JSON-RPC, no async runtime. | ADR 4 |
| 2026-12-08 | A socket path of 100 bytes or more moves to `$TMPDIR/archagent-<hash>.sock`. | ADR 4 |
| 2026-12-08 | The build ID is the version plus the binary's mtime. A client of another build restarts the daemon. | ADR 4 |
| 2026-12-08 | When the daemon cannot be reached, `check`, `module` and `view` run in-process with a notice. Daemon errors (for example config) are not retried. | ADR 4 |
| 2026-12-08 | Rechecks wait for 300 ms of quiescence. The default idle stop is 30 min. | ADR 5, ADR 13 |
| 2026-12-08 | Pool size: one worker per core, queue 4 × workers, wait 30 s. Outbox 32 events, stall limit 10 s. | ADR 15 |
| 2026-12-08 | The running limit follows headroom every 2 s; memory steps at 30/20/10% free, refusal under 5% (provisional). | ADR 15 |
| 2026-12-08 | archagent's own architecture rules run as `archunit` 0.0.4 tests in `crates/cli/tests/architecture.rs`: files under 300 lines, a std-only broker, a protocol that does not know the server, and no cycles among modules (crate roots excepted). | ADR 2 |
| 2026-12-08 | Durable daemon state is redb, not SQLite: pure Rust (ADR 3), and readers never wait for the one writer (MVCC). The data is key-value, not relational. redb locks the file, so only the daemon opens it. Values are JSON, so fields can be added without migrations. | ADR 3, ADR 7 |
| 2026-12-08 | Session IDs nest (`1`, `1.1`); a client key makes `register` idempotent; ending a session ends its subagents. | ADR 7 |
| 2026-12-08 | Agents register from their harness environment; a session ends when its process exits (PID plus start time, after jouet); the daemon lives while an agent does, then lingers 60 s (after pitchfork). | ADR 7 |
| 2026-12-08 | The Rust adapter parses with syn 3, as cccc-rs does, not tree-sitter (C, against ADR 3) or ra_ap_syntax (tolerant, but a large API that changes weekly). syn stops at the first syntax error; the file then reports a parse error and no facts. | ADR 3 |
| 2026-12-08 | Rust names compare exactly in the name axis: Rust spells types and functions apart by case (`Summary`, `summary`). TS names still compare without case and separators. | ADR 9 |
| 2026-12-08 | archagent checks itself with the root `archagent.toml` (layers enforced, tests exempt by a view). archunit stays for file size, the std-only broker, and cycles. | ADR 2 |
| 2026-12-08 | The `cycles` rule reports one finding per strongly connected file group, keyed by its first path, with the group size as the metric. A Rust module that uses its parent or crate root is no cycle edge (archunit excludes crate roots for the same reason). Edges are not weighed by kind; type-only imports count. | ADR 2 |
| 2026-12-08 | Checks take a machine-wide permit: a file lock on one of N slot files per user (N = cores), after mbx. Not a shared daemon or socket: the kernel frees a dead holder's lock, and a broken directory degrades to no permit. module.list and view.show take none. | ADR 15 |
| 2026-12-08 | A start timeout is an error; the CLI falls back to in-process only when the daemon cannot be reached. Replaces the earlier fallback rule. | ADR 4, ADR 15 |
