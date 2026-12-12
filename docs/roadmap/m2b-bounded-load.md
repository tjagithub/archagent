# Milestone 2b: bounded load

Status: done

- Crate `broker`, worker pool, per-root `Serial` rechecks, subscriber outboxes, `BUSY`, `missed` (ADR 15).
- Daemon lifetime lock and client start lock; no in-process fallback after a start timeout.
- Machine-wide permits: every check, in any daemon or `--no-daemon` run, holds a slot file lock (after mbx).
