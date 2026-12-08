# 10. Quality requirements

Targets are provisional until the first slice is measured.

| ID | Goal | Scenario | Target |
|---|---|---|---|
| Q1 | Determinism | Run `check` twice on the same snapshot and config | identical findings, byte for byte |
| Q2 | Low latency | Agent saves one TS file in a 100k-line repository, warm daemon | finding delivered within 300 ms p95 after quiescence |
| Q3 | Low latency | Cold start, 100k-line TS repository | full index within 20 s |
| Q4 | Low noise | A change creates 40 findings | first message has at most 3 items, grouped by signature |
| Q5 | Low noise | A finding does not change between edits | it is not sent again |
| Q6 | Adoptability | Legacy repository with every module at `observe` | zero messages, baseline recorded |
| Q7 | Tamper resistance | A runtime view tries to lower `complexity` to `off` | rejected, with a notice |
| Q8 | Cheap snapshots | `staged` check where 2 blobs are new | only 2 blobs parsed |
