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
vocab = "warn"
duplication = "off"

[[view]]
name = "legacy"
paths = ["legacy/**"]
complexity = "observe"
vocab = "off"

[[view]]
name = "domain"
paths = ["src/domain/**"]
complexity = { level = "enforce", max_cognitive = 10 }
```

- Levels merge through the view tree (see Views).
- Modules declare dependencies. A module whose dependency is off is turned off, with one notice.
- Packaging: built-in crates behind Cargo features, then external processes over JSON-RPC, later WASM components.
