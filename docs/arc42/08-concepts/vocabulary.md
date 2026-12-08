# SKOS vocabulary

- Source: Turtle or JSON-LD (`oxttl`), so standard vocabulary tools work. Optional TOML shorthand.
- One `skos:ConceptScheme` per bounded context.
- Identifiers are split (camelCase, snake_case) and normalised, then matched to labels.

| SKOS | Check |
|---|---|
| `prefLabel` | the required name in code |
| `altLabel` | error, with a rename code action |
| `hiddenLabel` | error, never suggested |
| `definition`, `scopeNote` | LSP hover, `term resolve` |
| `exactMatch`, `closeMatch` | the context map |
| `broader`, `narrower` | soft check on type and module hierarchy |

Strict naming applies to domain and application layers only.
