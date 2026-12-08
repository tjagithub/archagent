# Messaging and load

ADR 15. Work enters the daemon in three ways. Each has a bound and a policy for overload.

| Entry | Bound | When full |
|---|---|---|
| Connections | 256 | reply `BUSY`, close |
| Requests `check.run`, `module.list`, `view.show` | pool: one worker per core, queue of 4 × workers | wait 30 s, then `BUSY` (`-32001`) |
| File events | one pending timestamp per worktree | merge |
| Rechecks | `Serial`: one running and one waiting per worktree | merge |
| Events to a subscriber | outbox of 32 | drop the oldest; the next event has `missed` |

```mermaid
flowchart LR
  conn[connection threads] -- control --> state[(state)]
  conn -- work --> pool[pool: bounded queue, N workers]
  fs[notify] --> changes[changes: one timestamp per root] --> debounce --> serial[Serial per root] --> pool
  pool --> state --> outbox[outbox per subscriber] --> writer[writer thread] --> client
```

## Start and lifetime

- `<common>/archagent/daemon.lock`: `daemon run` takes it with `try_lock` or exits with "already runs". Only the
  holder removes a stale socket or binds a new one.
- `<common>/archagent/start.lock`: a client takes it before it starts or replaces a daemon, then checks again, so
  one client starts the daemon and the others connect to it.
- A client that times out while it starts the daemon reports an error. It does not run the engine in-process.

## Planned

- Durable outbox in SQLite with sequence numbers; `events watch --since <seq>` replays missed events.
