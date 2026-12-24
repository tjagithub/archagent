# Milestone 3: sessions and views

Status: done

1. Done: `session register|end|list|tree`, client keys and parent sessions, in a redb store.
2. Done: runtime views, `view open|close|tree` and `check run --view`, with roll-ups of closed views.
3. Done: `findings next|ack|defer`, once per view or session; claims on contexts, layers and path globs; claim notices in checks.
   Overlap through imports is built (milestone 5, step 5).
   Claims on concepts moved to [gaps](gaps.md): they need the vocabulary, which no milestone holds.
4. Done: an event log in redb, `seq` on each event, `events watch --since N` replays, then goes on live.
5. Done: pushed notifications are `findings.changed` and `view.closed` (with the roll-up), both logged and replayed.
6. Done: gix reads revisions, trees, the index, untracked files, blobs, worktrees, notes and trailers (ADR 6).
   Writing and merging notes, fetch and push run the git CLI, as gix has no push and no notes merge.
