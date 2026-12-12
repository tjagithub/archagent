# Views

A view is a nested window over the code, like a tracing span. It has a parent, it opens and closes,
and it inherits settings from its parent. Views replace separate path-scope and feedback-scope settings.

**Attributes:** `base` (a git ref), `paths`, `extent`, module levels, delivery budget, optional claim.

**Extent:**

| Extent | Contents |
|---|---|
| `change` (default) | findings the change introduced or made worse, against `base` |
| `touched` | `change`, plus pre-existing findings in touched code |
| `global` | every finding inside the view's paths |

**Tree:**

```
repo (global, from committed config)
├─ [[view]] legacy/**      levels lowered, observe only
├─ [[view]] src/domain/**  levels raised
├─ docs/archagent.toml     a folder file: levels, layers and contexts for docs/** (ADR 19)
└─ worktree feat-invoice   base = merge-base with main
   └─ session 7            extent = change
      └─ subagent 7.2      paths = src/billing/**
```

- **Static views** come from `[[view]]` blocks in committed config. They set levels by path. A folder's
  `archagent.toml` is a static view rooted at that folder; it can also hold layers and contexts for its subtree.
- **Runtime views** open with a session or task (`view open`) and close when it ends.
- Settings merge from the root to the innermost view. The innermost view wins.
- A runtime view can raise a level. Only a static view in committed config can lower one.
- A finding belongs to the innermost view that contains its node.
- Closing a view sends a summary to its parent, like a span end event: counts by signature and vector change.
- The global view is always available with `--extent global` or `view show repo`. It is never pushed.

**Runtime views as built (milestone 3):**

- `view open` returns an ID: `v1`, and `v1.1` for a child. `ARCHAGENT_VIEW` sets the parent and the view to check.
- A view belongs to one worktree and, optionally, one session. A child takes its parent's session by default.
- `paths` narrow: a path must match a glob of every view in the chain that sets `paths`.
- `base`, `extent` and `budget` come from the innermost view that sets them. Flags on `check run` still win.
- `raise MODULE=LEVEL` takes the highest level in the chain. A group key (`signature`) raises its members.
  A raised finding lists the chain's view IDs in `views`.
- A raise cannot create findings for a module at `off`: rules skip such modules before views apply.
- `view close` closes the open children first. Each view gets a roll-up from its own check without a budget:
  the summary, `fails`, and new or worse findings per module. The parent keeps its children's roll-ups.
- When a session ends, its open views close without a check. Their roll-up says `its session ended`.

**Pull delivery as built (milestone 3):**

- `findings next` sends one budget of findings to a recipient: the view if set, else the session. Then it marks them sent.
- A sent, acknowledged or deferred finding is not sent again to that recipient until its level or metric changes.
  Then it goes out again and is listed as `redelivered`.
- `findings ack` and `defer` take finding keys. A closing view lists its deferred keys in its roll-up.
- The summary and `fails` still count every finding, sent or not. `check run` shows everything and marks nothing.
- Pushed events (`events watch`) do not use these marks yet.

**Comparison (original → changed):**

Every view holds two snapshots of its nodes. Comparison is part of every result, not a separate report.

- The two sides are snapshots ([snapshots.md](snapshots.md)). The defaults are `base` → `worktree`.
- Each finding has a status: `new`, `worsened`, `improved`, `resolved` or `unchanged`.
- A finding follows its file when the file moves (at least half the text is the same, as in `git diff -M`). It is `new`
  when the new place is stricter: a higher level, a lower budget, or a break between other layers.
- Each finding shows the values before and after, for example `cognitive 8 → 14 (budget 10)`.
- Quality vectors compare axis by axis. `vector show --compare` draws both radar polygons on top of each other.
- Position vectors compare a new definition with the original definitions it overlaps.
- `improved` and `resolved` are reported too. On merge they tighten the baseline (the ratchet).

```
view feat-invoice  base main@3f2c1a  →  worktree (2 uncommitted)
axis          original  changed
complexity      0.82  →  0.71   worsened
cohesion        0.64  →  0.70   improved
vocabulary      0.90  →  0.90
findings: 2 new · 1 worsened · 1 resolved
```

**What `change` contains:**
1. Findings on nodes that the change added or modified, against `base`.
2. Findings on other nodes that the change made worse (found through the graph, for example a caller that now breaks a rule).

**How it is delivered:**
- **Budget:** at most N items per message (default 3). The rest is a count and a cursor: `findings next`.
- **Ranking:** severity, then distance from the current edit, then recency.
- **Grouping:** many instances of one signature become one item with one fix and a count.
- **Deduplication:** a finding is sent once. It is sent again only if it changes or regresses.
- **Quiescence:** findings are sent when an edit burst settles, not on every keystroke.
- **Order:** hard errors first. Heading and archetype warnings wait until no errors are open.
- **States:** new → delivered → acknowledged or deferred → resolved, or regressed.
- **Subagents** get findings for their own view. The parent gets the summary when the child view closes.
