# Profiling with hotpath

Measured on 2026-12-10. Build with `--release --features hotpath`.

- hotpath 0.33.3 (https://hotpath.rs) times the functions marked `#[hotpath::measure]`, behind the cli feature `hotpath`.
  With the feature off only `hotpath` and `hotpath-macros` are built, and the macros expand to nothing.
- Run: `HOTPATH_METRICS_SERVER_OFF=true HOTPATH_OUTPUT_PATH=<file> HOTPATH_REPORT=functions-timing archagent …`. Without
  these it serves metrics on localhost:6770 and prints the report to stdout, after the `--json` output.
- The daemon writes its report when it stops. Run `daemon run` with its own output path, as the client writes one too.
- zod at 9758cb6, wall time without the profiler: cold 0.84 s debug, 0.08 s release; warm daemon 0.19 s debug,
  0.03 to 0.04 s release. Quote release times: debug is five to ten times slower.
- Cold release (87 ms): parsing 41 ms, both `evaluate` calls 18 ms, reading and hashing the worktree 15 ms.
- Warm check in the daemon (about 32 ms): both `evaluate` calls 18 ms, the worktree 10 ms, 11 repository opens 2 ms.
  The blob cache does its job: `Engine::analyze` takes about 0.1 ms per side. If larger repositories need it, keep the
  base side's findings per commit and policy, then skip the hash of files whose index stat matches.
