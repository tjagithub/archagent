# Modules

Every axis, signature, rule, extractor and surface is a module. Each view sets its level.

| Level | Behaviour |
|---|---|
| `off` | not loaded, not computed |
| `observe` | computed and recorded, no messages |
| `warn` | notifications |
| `enforce` | fails `check` and the ratchet |

```toml
[modules]
complexity = "enforce"
coupling = "off"
skipped-headings = "off"   # one finding of `markdown:structure`

[[view]]
name = "legacy"
paths = ["legacy/**"]
complexity = "observe"
coupling = "warn"

[[view]]
name = "domain"
paths = ["src/domain/**"]
complexity = { level = "enforce", max_cognitive = 10 }
```

Built-in rules. The first four judge imports and default to `enforce`; `types:any-crossing`
defaults to `off`, and the others to `warn`:

- `layers`: `[[layer]]` blocks with `may_import` and `deny_packages`. In TypeScript, `import()`, type imports, bundler
  queries (`./w.ts?worker`) and JSON files count like any import, here and in the
  cycle rules.
- `cycles`: one finding per group of files that import each other. It shows the shortest loop and counts the
  group's files, so a growing group is worse. A Rust module that uses its parent or crate root is no cycle edge.
  Files where `cycles` is `off` leave the graph, and so do generated files: `.gen.` or `.generated.` in the name, or a
  `__generated__` folder. A group that spreads to another directory stays the same finding, and is worse.
- `type-cycles` (warns): a group that only type imports close (`import type`, `import { type A }`, `import("./x").T`), as
  nothing loops at run time. It runs where `cycles` does, never at a higher level. A group with a runtime loop in it is
  reported as `cycles` alone.
- `unresolved`: a TypeScript import of a file that does not exist, relative or through an alias such as `@/x`. A file that
  git ignores counts as generated, so it is not reported. Rust is left to its compiler.
- `package-paths`: a relative import into another named package. Import the package by its name.
- `coupling` (warns): an import between files that different rule files judge. It states the fact, with no fix.
- `signature:<name>`: overlap signatures (see [Vectors](vectors.md)). `signature:homonym` reads `[[context]]` blocks.
- `complexity`: cognitive complexity per function against `max_cognitive` (15).
- `types:any-crossing` (off): an `any` that enters a `.ts` file from outside: an import, the result of a call into
  another layer, package or global, or a parameter of an export. Casts and annotations are accepted. It needs
  `[types] typescript` (ADR 20). A covered file that no `tsconfig.json` includes is a finding. So are types that are
  unavailable, so at `enforce` a check that could not run fails.

## Finding names

Each finding has a name, shown in brackets at the end of its first line: `a.md:9  … [skipped-headings]`. A rule with
one kind of finding gives it the rule's name, which is not repeated there. `archagent explain` lists the names, and
`archagent explain <name>` says what one means and why it is reported.

- `[modules]`, a `[[view]]` and a folder's file set a level by name, as they do for a rule. In one table the finding
  beats its rule, and the rule beats its group (`markdown`). A view beats `[modules]`, whichever of the three it sets.
- A finding can be on while its rule is off.
- `markdown:dialect` uses its feature IDs (`"gfm.table"`, quoted for the dot).
- A name that is no rule, group or finding gives a notice. It is no error, because a check also reads the
  `archagent.toml` of the base, where a typo stays until the fix is merged.
- Keys do not hold the name, so accepts and baselines stay valid.

## Composition

- Levels merge through the view tree (see Views).
- Modules declare dependencies. A module whose dependency is off is turned off, with one notice.
- Packaging: built-in crates behind Cargo features, then external processes over JSON-RPC, later WASM components.
