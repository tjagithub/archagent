# Messaging and load

ADR 15. Work enters the daemon in three ways. Each has a bound and a policy for overload.

| Entry | Bound | When full |
|---|---|---|
| Connections | 256 | reply `BUSY`, close |
| Requests `check.run`, `module.list`, `view.show` | pool: one worker per core, queue of 4 × workers | wait 30 s, then `BUSY` (`-32001`) |
| Running checks | limit from headroom, 1 to workers | wait in the queue |
| Checks on the machine | one permit per core, shared by all daemons and `--no-daemon` runs | poll until a permit is free |
| File events | one pending timestamp per worktree | merge |
| Rechecks | `Serial`: one running and one waiting per worktree | merge |
| Events to a subscriber | outbox of 32 | drop the oldest; the next event has `missed` |
| Event log | the newest 1024 events in redb | trim the oldest; a replay past them has `missed` |

```mermaid
flowchart LR
  conn[connection threads] -- control --> state[(state)]
  conn -- work --> pool[pool: bounded queue, N workers]
  fs[notify] --> changes[changes: one timestamp per root] --> settled[settled: 300 ms of quiescence] --> serial[Serial per root] --> pool
  pool --> state --> outbox[outbox per subscriber] --> writer[writer thread] --> client
```

## Headroom

When work arrives and when a job ends, the daemon samples the one-minute load average and free memory
(`kern.memorystatus_level` on macOS, `MemAvailable` on Linux). An idle daemon takes no samples. The limit is the number of cores minus the load of other processes, then capped by memory:
under 30% free half the workers, under 20% a quarter, under 10% one. `daemon status` shows the limit and the sample.
Under 5% free, checks get `BUSY` and a client does not start a daemon. A lowered limit never stops a running check.

## Waiting

No thread sleeps in a loop. Each one blocks until an event or its own deadline:

| Who waits | Wakes for |
|---|---|
| Worker | a job it may take, or a higher limit |
| File changes | the first change of a worktree, then the end of its quiescence |
| Lifetime | the idle stop, or 2 s after a job to return freed memory |
| Process exits | the kernel: `EVFILT_PROC` on macOS, a pidfd in epoll on Linux |
| Client that starts a daemon | a byte on the daemon's stdout once the socket is open, or its end if the daemon fails |
| Client that replaces a daemon | the release of `daemon.lock` |

The first three use `Signal<T>` from the broker. Machine permits are the one exception, below.

## Machine permits

Each repository has its own daemon, so the pool alone does not bound the machine. Every check (`check.run`, a
recheck, `--no-daemon`) first takes a permit: an OS lock on one of the files `slot-0` … `slot-<cores-1>` in a
per-user directory (`~/Library/Caches/archagent/permits` on macOS, `$XDG_CACHE_HOME` or `~/.cache` elsewhere;
`ARCHAGENT_PERMITS_DIR` and `ARCHAGENT_PERMITS` override). The kernel frees the lock when the holder exits, so
a killed check leaks nothing. Waiters poll every 2 ms, backing off to 25 ms, with jitter,
only while every slot is taken: no file lock can wait for any of N slots. When the directory
cannot be used, the check runs without a permit: the pool is a courtesy, not a dependency. Processes with
different slot counts share the lower slots, so the largest count wins and nothing deadlocks. The design follows
jdx's mbx. `daemon status` shows the permits held. `module.list` and `view.show` take none.

## Start and lifetime

- `<common>/archagent/daemon.lock`: `daemon run` takes it with `try_lock` or exits with "already runs". Only the
  holder removes a stale socket or binds a new one.
- `<common>/archagent/start.lock`: a client takes it before it starts or replaces a daemon, then checks again, so
  one client starts the daemon and the others connect to it.
- A client that times out while it starts the daemon reports an error. It does not run the engine in-process.

## Event log

Two notifications are pushed: `findings.changed` when a worktree's findings change, and `view.closed` with the
roll-up when a view closes (by `view close` or with its session). Each is logged in the store (`events` table) before it is queued, and carries its sequence number as `seq`
(`#N` in text output). The numbers survive daemon restarts. `events watch --since N` replays the logged events
after N for its worktree (or all, with `--all`), then goes on live. Logging and queueing, and replay and
subscribing, hold the same lock, so a watcher gets no event twice and none is lost between replay and live.
A logged event holds at most the config budget of findings; the rest count in `more`. When the log no longer
holds the events after N, the first replayed event counts the gap in `missed`, events of other worktrees included.

## Session state

`session.watch` is for displays. It pushes `session.state`: the session's worktrees (rules, changed files, counts and
the 20 most severe open findings each) and the open claims, whole each time. It is not logged and has no `seq`, since
each state replaces the one before. One thread per watcher waits on the `Board` signal, which each recheck, worktree
change, session change and claim raises. Changes that come while a state is built or written merge into the next one,
and an equal state is not sent again. The counts use the range of the end-of-turn check. The stream ends with the
session, the daemon or its reader.

`plugin/` is such a display, a Claude Code mod. It starts `archagent --json session watch`, draws a card above the
prompt and the `/archagent` pane, and raises a toast for a new finding. It decides nothing: the hooks refuse and check.
