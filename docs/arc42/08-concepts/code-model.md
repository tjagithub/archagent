# Code model

- Graph nodes: files, modules, symbols, definitions, SKOS concepts.
- Graph edges: imports, includes, calls, references, `inScheme`, `broader`, `exactMatch`.
- Extractors per language. TS uses `oxc_parser` and `oxc_resolver`. Rust uses `syn` and `cargo metadata`. Others use `tree-sitter`.
- Complexity comes from `cccc-core` and its language adapters, linked as crates.
- Store: SQLite, incremental by blob ID.
