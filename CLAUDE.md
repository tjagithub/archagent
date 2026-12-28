# archagent

Deterministic architecture enforcement for coding agents. Pure Rust workspace, `crates/*`.
Design: `docs/arc42/`, decisions: `docs/adr/README.md`, plan and gaps: `docs/roadmap/` (`README.md` lists the milestones).

## Notes

Keep `docs/dev-notes/` current as you work: add an entry to the day's file (`YYYY-MM-DD.md`) per milestone or surprise, and its title to `docs/dev-notes/README.md`
(what was done, what was learned, doc/code mismatches). Record design decisions in the decision log, not there.

## Commands

- Test: `jouet test --cmd -- mise exec -- cargo nextest run --manifest-path Cargo.toml --workspace`
  (`.config/nextest.toml`: daemon end-to-end tests run at most 4 at once; a test is killed after 2 minutes). No doctests.
- Tests: `proptest` in every crate (commit `proptest-regressions/`); `mockall` only in `hook`, for the `Port` trait.
- Lint: `jouet test --cmd -- cargo clippy --manifest-path Cargo.toml --workspace --all-targets -- -D warnings`
- Format: `cargo fmt --manifest-path Cargo.toml --all` (`rustfmt.toml`: 120 columns, `use_small_heuristics = "Max"`)
- Self-check: `target/debug/archagent -C . --no-daemon check run` (rules in `archagent.toml`; exit 1 on an enforced finding).
- Mod (`plugin/`): `claude plugin validate plugin`; `claude plugin test` with `plugin/` as the working directory.
- Profile: build with `--release --features hotpath`; environment and reading notes in `docs/dev-notes/profiling.md`.
- Release: `mise run release X.Y.Z` (`mise-tasks/release`): checks main is clean and not behind, runs `mise run ci`,
  bumps `Cargo.toml`, `Cargo.lock` and `plugin.json`, regenerates `crates/cli/archagent.usage.kdl`, commits, tags and pushes; `.github/workflows/release.yml` publishes.
  Ask before running it (it pushes; CI minutes). `mise run upgrade`, part of `ci`, updates a live session from the last release to a release build. `mise tasks` lists the others.
- Binary: `target/debug/archagent`. Smoke tests use a `mktemp -d` git repo; stop any daemon they start (`archagent -C <dir> daemon stop`).

## Conventions

- Edition 2024: clippy wants let chains instead of nested `if let`.
- Unit tests in `src/tests.rs` (`#[cfg(test)] mod tests;`); end-to-end tests in `crates/*/tests/` with `tempfile`.
- Serde: a `Vec` field with `skip_serializing_if` also needs `default`, or it does not deserialize.
- No sleep loops: wait on a `Signal`, a channel or the kernel (`docs/arc42/08-concepts/messaging.md`, Waiting).
- Files stay under 300 lines; split by responsibility.
- Architecture rules for this workspace: `crates/cli/tests/architecture.rs` (archunit). Keep it passing.
