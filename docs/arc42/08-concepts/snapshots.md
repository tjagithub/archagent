# Worktrees

- Discovery from `git worktree list --porcelain`, then a watch on `<common-dir>/worktrees/`.
- Nested worktrees (for example `.worktrees/`) are skipped by the parent checkout's watcher.
- Parsed files are cached by git blob ID. Identical files across worktrees are parsed once.
- Each worktree graph is the base graph plus an overlay of its changed files.
- Each worktree is compared with its merge-base against the target branch.
- Cross-worktree checks: semantic conflicts before merge, overlapping claims, vocabulary drift, merge order.

## Snapshots

A snapshot is a set of blob IDs. Any two snapshots can be compared.

| Name | Contents | Source |
|---|---|---|
| `base` | merge-base with the target branch | commit tree |
| `head` | the current commit | commit tree |
| `staged` | what the next commit will contain | `.git/index` |
| `worktree` | everything on disk, including unstaged changes | file hashes |
| `<ref>`, `<sha>` | any commit | commit tree |

- Trees and the index are read with `gix`, without git subprocesses. Only notes writes, fetch and push run `git`.
- Links and submodules are known paths without text, in every kind of snapshot. A link's target is read under its own
  path.
- A new snapshot parses only blobs that are not in the cache yet.
- Its graph is an overlay on the closest cached snapshot. Snapshots are kept in an LRU.

## Comparisons

The grammar is the same as `git diff`.

| Expression | Compares |
|---|---|
| `staged` | `staged` against `head` |
| `worktree staged` | what is not staged yet |
| `A..B` | B's tree against A's tree |
| `A...B` | B against the merge-base of A and B |
| `<sha>^!` | one commit against its parent |

**Default comparisons by caller:**

| Caller | Comparison |
|---|---|
| agent while editing | `base...worktree` |
| pre-commit | `staged` |
| CI | `base...head` |

## Commit comparisons

1. **Report:** the vector change of one commit against its parent (`commit report`).
   `vector bisect` finds the commit where an axis got worse.
2. **Simulate:** apply a commit to another base in memory (`git merge-tree --write-tree` or the `gix` equivalent),
   then compute vectors on the result (`commit simulate --onto`).
   This answers backport safety and merge order, and it drives cross-worktree conflict checks.

A textual conflict is reported as a conflict. The semantic check runs only on files that merged cleanly.
