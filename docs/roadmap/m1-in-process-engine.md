# Milestone 1: in-process engine

Status: done

- Crates: `core` (config, levels, views, findings, delivery), `snapshot` (gix; the git CLI only for notes writes, fetch and push), `lang-ts` (oxc, cccc-es), `rules`, `engine`, `cli`.
- Snapshots `base`, `head`, `staged`, `worktree` and any revision, compared with git diff grammar.
- TS extractor: imports, top-level definitions, function complexity.
- Axes `name`, `exact-name`, `scope`, `visible-name`, `kind`, `namespace`, `value`, later `exported`, `file`, `context`, `members`, `fixed`. Signatures `conflicting-truth`, `duplicate-definition`, `shadowing`, later `homonym`, and `[[signature]]` blocks. A signature with an unknown axis is disabled with a notice.
- Layer rules (`may_import`, `deny_packages`) and `complexity` (`max_cognitive`).
- Static `[[view]]` blocks. Delivery with extent, budget, grouping and pages.
- Commands: `check run [RANGE]`, `module list`, `view show <path>`. Exit 1 when an enforced finding is new or worse, exit 2 on usage or config errors.
