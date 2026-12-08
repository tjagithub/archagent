# 7. Deployment view

```mermaid
flowchart TB
  subgraph host["Developer machine"]
    subgraph repo["Git repository"]
      common[".git (common dir)<br/>archagent/daemon.sock, pid, store.redb"]
      main["main worktree"]
      wt1["worktree feat-a"]
      wt2["worktree feat-b"]
    end
    d["archagent daemon (one per repository)"]
    c1["agent session (CLI / events watch)"]
    c2["editor (LSP)"]
  end
  ci["CI runner: archagent check run base...head --no-daemon"]
  d --- common
  d -. watches .- main & wt1 & wt2
  c1 & c2 --> d
```

- The first client call starts the daemon. It writes the socket and pid lock in the common dir.
- Clients compare versions on connect. On a mismatch, the daemon restarts.
- The daemon stops after an idle timeout (`ARCHAGENT_IDLE_SECS`, 30 min). It never stops while an agent with
  a live process has an open session. Once every such agent has exited, it stops after `ARCHAGENT_LINGER_SECS`
  (60 s) without requests.
- Committed files: `archagent.toml` (modules, views, signatures), the SKOS vocabulary, the baseline.
- Local state: `store.redb` in the common dir. Sessions live there, so deleting it ends every session.
  The blob cache and graph, when they move there, can be rebuilt.
- CI installs the binary and runs `--no-daemon`. It reads the same committed files.
