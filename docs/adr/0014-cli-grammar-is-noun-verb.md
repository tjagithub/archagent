# 14. CLI grammar is noun verb

- Status: accepted
- Date: 2026-12-08

> In the context of a CLI with many areas, facing a flat command list, we decided for noun verb grammar, and neglected flat subcommands, to achieve discoverable commands that map to protocol groups, accepting longer commands.

## Context

The CLI has many areas (daemon, views, vectors, commits, modules).

## Decision

Use `archagent <noun> <verb> [--param]` for every command.

## Consequences

- Commands are discoverable by noun.
- Each noun maps to a group of protocol methods.
