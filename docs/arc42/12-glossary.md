# 12. Glossary

Generated from [glossary.ttl](glossary.ttl) (SKOS). Edit the Turtle file, not this table.
archagent checks its own code against this vocabulary.

| Term | Definition | Also called | Avoid |
|---|---|---|---|
| View | A nested window over the code, like a tracing span, with a base, paths, extent, levels and a budget. | span | scope |
| Extent | How much of a view an agent sees: change, touched or global. |  |  |
| Snapshot | A set of blob IDs: base, head, staged, worktree or any commit. | tree |  |
| Comparison | Two snapshots compared with git diff grammar. | diff |  |
| Finding | One result of a rule, axis or signature, with a status and original → changed values. | diagnostic | issue, violation |
| Axis | One dimension of a vector, with a feature extractor and a similarity score. | dimension |  |
| Context | A part of the code in which a name has one meaning: a `[[context]]` block, else a package or crate. | bounded context |  |
| Homonym | One exported name with two meanings in one context. |  |  |
| Signature | A named pattern of axes that are the same and axes that differ. | overlap pattern |  |
| Position vector | The place of a definition on the axes, used to find overlap. |  |  |
| Quality vector | The radar of quality axes for a node, each 0 to 1, higher is better. | radar |  |
| Footprint | The weighted set of nodes and concepts a session has edited or claimed. |  |  |
| Archetype | A reference quality vector for an anti-pattern, for example a god module. | anti-pattern |  |
| Session | One agent or subagent registered with the daemon, bound to a worktree. | agent session |  |
| Claim | A reservation of graph scope (context, module or concept) by a session. | lock |  |
| Module | A part of archagent that a view can turn off: axis, signature, rule, extractor or surface. | plugin |  |
| Level | How a module runs in a view: off, observe, warn or enforce. | mode | severity |
| Baseline | Recorded findings and vectors that only new or worse results are judged against. | ratchet |  |
