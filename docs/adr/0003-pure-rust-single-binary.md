# 3. Pure Rust, single binary

- Status: accepted
- Date: 2026-12-08

> In the context of an engine that parses code, stores a graph and serves LSP and MCP, facing two runtimes and a process boundary, we decided for pure Rust in one binary, and neglected a TS frontend with a Rust backend, to achieve one build and in-process oxc and cccc, accepting that the core accepts Rust contributions only.

## Context

The engine needs parsers, a graph store, an RDF parser, an LSP server and an MCP server. `cccc` and `jouet` are Rust.

## Decision

Write archagent in Rust as one binary that is the CLI, daemon, LSP server and MCP server.
TS uses `oxc_parser` and `oxc_resolver`. Complexity uses `cccc-core` and its adapters as crates.

## Consequences

- No Node runtime and no process boundary for TS analysis.
- `cccc-es` also uses oxc, so TS has one parser for graph and complexity.

## Alternatives considered

- TS frontend with Rust backend: two build systems and IPC for no gain.
