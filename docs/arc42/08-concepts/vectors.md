# Vectors

## Position vector (overlap)

Every definition has a position on a set of extendable axes.
Built-in axes: `name`, `exact-name`, `scope`, `visible-name`, `exported`, `file`, `context`, `kind`, `namespace`, `value`, `fixed`, `members`.
Planned: concept, AST shape, type signature.

An axis is a trait: extract a feature from a node, and score the similarity of two features.
Candidate pairs come from indexes (normalised name, concept, AST shape MinHash), never all pairs.

**Signatures** name a pattern of same and different axes. They are declared in config.

| Same | Different | Signature |
|---|---|---|
| exact name, scope, kind, fixed | value | conflicting source of truth |
| exact name, visible by bare name, namespace (type/value) | kind | shadowing |
| exact name, exported, context, namespace (type/value) | file, members | homonym: one name, two meanings |
| concept, shape | name | duplication under another name |
| concept | context, no SKOS mapping | broken context boundary |

```toml
[[signature]]
name = "conflicting-truth"
same = ["name", "exact-name", "scope", "kind", "fixed"]
differ = ["value"]
severity = "error"
```

**Fixed values.** `fixed` holds when both initializers are the same on every run: literals, and operators, arrays, objects
and fixed names of the same file. A call, a parameter or an imported name makes a value computed. Every Rust `const`
and `static` is fixed.

**Homonyms.** A name may mean two things in two bounded contexts, not in one. The `context` of a file is the
`[[context]]` block whose glob has the longest literal prefix, else its nearest package or crate. `members` is the
shared part of the field, method and variant names. It is unknown, and the pair stays quiet, when a type inherits,
is a union or has a computed key.

```toml
[[context]]
name = "shipping"
paths = ["src/shipping/**"]
```

## Quality vector (radar)

Each axis is 0–1, higher is better. Computed per function, module, context, worktree and session.

| Axis | Source |
|---|---|
| Complexity | `cccc` cognitive score against the layer budget |
| Coupling | outgoing dependencies, instability |
| Cohesion | share of references that stay inside the module |
| Boundary conformance | layer and context violations |
| Vocabulary alignment | share of identifiers that match a SKOS `prefLabel` |
| Duplication | near-duplicate symbols |
| Abstraction balance | distance from the main sequence, \|A + I − 1\| |
| Size | lines and symbols against budget |
| Test proximity | tests that reach the node in the graph |

- **Hard:** an axis crosses its budget.
- **Heading:** the trend over the last edits crosses the budget within *k* edits. One bad step does not trigger it.
- **Archetypes:** anti-patterns are stored as reference vectors (god module, utility dump, anemic model).
  A module close to one by cosine similarity gets a warning.

## Footprint vector

A weighted set of graph nodes and concepts per session, from edits and claims.
Similar footprints give an overlap warning. A footprint that leaves its claim gives a scope-creep warning.
