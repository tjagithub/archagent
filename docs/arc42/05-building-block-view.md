# 5. Building block view

## Containers (C4 level 2)

All containers ship in one binary. Clients are thin. The daemon holds the state.

```mermaid
C4Container
  title archagent: containers
  System_Ext(agent, "Coding agent")
  System_Ext(editor, "Editor")
  System_Ext(git, "Git repository")
  System_Boundary(b, "archagent binary") {
    Container(cli, "CLI", "Rust, clap", "archagent noun verb commands")
    Container(lsp, "LSP adapter", "Rust, tower-lsp-server", "Diagnostics, hover, code actions")
    Container(mcp, "MCP adapter", "Rust, rmcp", "Graph and vocabulary queries")
    Container(daemon, "Daemon", "Rust", "Watcher, index, rules, views, delivery")
    ContainerDb(store, "Store", "redb", "Blob cache, graph, baseline, findings")
  }
  Rel(agent, cli, "Runs", "shell")
  Rel(agent, mcp, "Calls tools", "MCP stdio")
  Rel(editor, lsp, "Opens", "LSP stdio")
  Rel(cli, daemon, "Requests, events", "JSON-RPC, Unix socket")
  Rel(lsp, daemon, "Requests, events", "JSON-RPC, Unix socket")
  Rel(mcp, daemon, "Requests", "JSON-RPC, Unix socket")
  Rel(daemon, store, "Reads, writes")
  Rel(daemon, git, "Reads trees, index; watches files", "gix, notify")
```

## Components (C4 level 3): crates

```mermaid
flowchart LR
  cli & lsp & mcp --> client --> protocol
  daemon --> protocol & core & graph & vectors & rules & vocab & lint & broker
  rules & vectors --> graph & vocab
  graph --> lang-ts & lang-rust & lang-md
  graph & vectors & rules & vocab & lint --> core
```

```
crates/
  core/       config, modules and levels, findings, baseline, the facts every language adapter reports
  protocol/   JSON-RPC message types
  graph/      nodes, edges, redb store, blob cache
  lang-ts/    oxc extraction and resolution
  lang-rust/  syn extraction, cccc-rs complexity, crate names from Cargo manifests
  lang-md/    comrak extraction for Markdown: frontmatter, headings, links, code fences, syntax uses (ADR 17)
  vocab/      SKOS loading, identifier matching
  vectors/    axis trait, signatures, quality vector, footprints
  rules/      layers, boundaries, import cycles, complexity
  lint/       external linter adapters
  daemon/     watcher, worktrees, sessions, delivery, socket server, lifetime lock
  hook/       answers to Claude Code hook events, through a port the daemon (or the CLI alone) provides
  broker/     bounded mailboxes, worker pool, per-key serial actors (std only)
  store/      redb state that outlives the daemon: sessions (next: events, runtime views, acks)
  client/     connect or start the daemon
  cli/  lsp/  mcp/
```

Protocol: JSON-RPC 2.0. Requests (`check`, `graph.query`, `term.resolve`, `place.suggest`) and notifications
(`findings.changed`, `vector.heading`, `view.closed`).
