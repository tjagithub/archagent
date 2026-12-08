# 11. Risks and technical debt

| Risk | Effect | Mitigation |
|---|---|---|
| Attribution inside one worktree | Wrong session blamed when several share a worktree | One worktree per agent; client identity; claims as a hint |
| False positives in overlap and vocabulary checks | Agents learn to ignore findings | `observe` level first; tunable thresholds; grouping and budget |
| SKOS authoring effort | Teams skip the vocabulary | Optional TOML shorthand; suggest terms from frequent identifiers |
| Overlap with jouet claims | Two claim systems | Decide integration (open question) |
| `commit simulate` cost on large repositories | Slow merge-order answers | Overlay on cached snapshots; compute on request only |
| Push depends on client support | Some agents never see notifications | `events watch` stream and LSP; MCP for pull |
| Stale or crashed daemon | Wrong or missing findings | Version check on connect; restart; `--no-daemon` fallback |
