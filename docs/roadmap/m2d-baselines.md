# Milestone 2d: baselines

Status: done

- `baseline record|show|push|fetch`: findings per commit in git notes, reused by `check` for the same build and policy.
- `check run --accept KEY` and `Archagent-Accept` trailers (when the base allows them), shown with their source (ADR 16).
- `archagent usage`: a usage spec with read/write effects per command, checked against clap by a test.
