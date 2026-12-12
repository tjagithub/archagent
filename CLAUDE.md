# archagent

Deterministic architecture enforcement for coding agents. Pure Rust workspace, `crates/*`.
Design: `docs/arc42/`, decisions: `docs/adr/README.md`, plan and gaps: `docs/roadmap.md`.

## Notes

Keep `docs/dev-notes.md` current as you work: add a dated entry per milestone or surprise
(what was done, what was learned, doc/code mismatches). Record design decisions in the decision log, not there.

## Commands

- Test: `jouet test --cmd -- cargo test --manifest-path Cargo.toml --workspace`
- Lint: `jouet test --cmd -- cargo clippy --manifest-path Cargo.toml --workspace --all-targets -- -D warnings`
- Format: `cargo fmt --manifest-path Cargo.toml --all` (`rustfmt.toml`: 120 columns, `use_small_heuristics = "Max"`)
- Self-check: `target/debug/archagent -C . --no-daemon check run` (rules in `archagent.toml`; exit 1 on an enforced finding).
- Mod (`plugin/`): `claude plugin validate plugin`; `claude plugin test` with `plugin/` as the working directory.
- Profile: build with `--release --features hotpath`; environment and reading notes in `docs/dev-notes.md` (hotpath).
- Release: bump `version` in `[workspace.package]` of `Cargo.toml`, commit, push `main`, then push a tag `vX.Y.Z`;
  `.github/workflows/release.yml` builds and publishes it. Ask before pushing a tag (CI minutes).
- Binary: `target/debug/archagent`. Smoke tests use a `mktemp -d` git repo; stop any daemon they start (`archagent -C <dir> daemon stop`).

## Conventions

- Edition 2024: clippy wants let chains instead of nested `if let`.
- Unit tests in `src/tests.rs` (`#[cfg(test)] mod tests;`); end-to-end tests in `crates/*/tests/` with `tempfile`.
- Serde: a `Vec` field with `skip_serializing_if` also needs `default`, or it does not deserialize.
- No sleep loops: wait on a `Signal`, a channel or the kernel (`docs/arc42/08-concepts/messaging.md`, Waiting).
- Files stay under 300 lines; split by responsibility.
- Architecture rules for this workspace: `crates/cli/tests/architecture.rs` (archunit). Keep it passing.
