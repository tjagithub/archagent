# 15. Bounded mailboxes and a worker pool, not a broker

- Status: accepted
- Date: 2026-12-08

> In the context of one daemon that serves many agents, facing bursts of checks, file events and slow subscribers that can exhaust threads, memory or the host, we decided for bounded mailboxes, a dispatcher and a fixed worker pool inside the daemon, with lock files for daemon start, and neglected an external message broker, to achieve load that stays bounded where it enters, accepting `BUSY` replies and dropped events that clients must handle.

## Context

The milestone 2 daemon started one thread per `check.run`, ran all rechecks on one thread, and wrote events to
subscribers under a lock. Nothing limited the work it accepted. A separate broker process would only move the
unbounded queue into another process. On 2026-12-08 a load test started 1,623 `archagent` processes in 16 s: each
client could spawn its own daemon, and daemons deleted each other's sockets. The host's display driver failed.

## Decision

- Crate `broker` (std only): `Mailbox` (bounded, with `Reject`, `DropOldest` or `Wait` when full), `Pool`
  (fixed workers, bounded queue, panics caught) and `Serial` (one actor per key: one job runs, one waits, requests merge).
- The dispatcher answers control methods on the connection thread. `check.run`, `module.list` and `view.show` go to
  the pool. A full queue waits up to 30 s, then answers `BUSY` (`-32001`).
- Rechecks go through `Serial` keyed by worktree root. File events merge at the source: one timestamp per root.
- Each subscriber has an outbox of 32 events and its own writer thread. A full outbox drops the oldest event and the
  next event carries `missed`. A writer stalled for 10 s closes the subscription.
- At most 256 connections; more get `BUSY`.
- The pool size is a ceiling, not a target. When work arrives or ends, the daemon samples the load average and free memory and sets
  how many workers may run: idle cores not used by other processes, scaled down as memory runs low, at least 1.
  Below 5% free memory, work gets `BUSY` and clients do not start a daemon.
- `<common>/archagent/daemon.lock` is held for the daemon's life; a second daemon exits, and only the holder
  creates or removes the socket. Clients take `start.lock` before they start or replace a daemon. A start timeout is
  an error, not a reason to run in-process.

## Consequences

- Memory and threads have fixed upper bounds: workers, queue, outboxes, connections.
- Clients see `BUSY` and `missed`, and must retry or run `check run` again.
- Events are not durable yet. A durable outbox with sequence numbers and `events watch --since` is planned.
- Load tests run as bounded unit tests of the broker, not as many processes on a developer machine.
