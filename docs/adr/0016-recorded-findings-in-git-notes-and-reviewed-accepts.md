# 16. Recorded findings in git notes, and accepts that show in review

- Status: accepted
- Date: 2026-12-09

> In the context of CI and agents that compare a change with its base, facing checks that evaluate the base again on every run and accepted regressions that must stay reviewable, we decided for findings recorded per commit in git notes under `refs/notes/archagent`, and accepts from a `--accept` flag or an `Archagent-Accept` commit trailer that the base's policy must allow, and neglected a baseline file in the tree and accepts stored in notes, to achieve a shared baseline per commit and waivers that show in review, accepting notes that must be pushed and fetched on purpose.

## Context

`check` compares a change with its base. Without a stored result it evaluates the base again on every run, and
every branch needs its own baseline. A baseline file in the tree conflicts on every merge and can be edited by the
change it should judge. A change that makes a finding worse on purpose needs a waiver, and the waiver must be
visible to the reviewer. tak (jdx) solves the same problem with git notes and commit trailers.

## Decision

- `baseline record [REV]` evaluates a commit and adds a set to its note in `refs/notes/archagent`. Each line is
  JSON: `{"v":1,"tool","policy","count"}` heads a set, `{"v":1,"tool","policy","finding"}` holds one finding.
- `tool` is the version (a debug build adds the binary's mtime). `policy` is a hash of the `archagent.toml` bytes.
  A set is complete when its count matches its findings.
- `check` reuses the base's set only when tool and policy match the current ones; the base label then ends with
  `(recorded)`. Otherwise it evaluates the base as before. A branch's baseline is the note at its merge base.
- Notes merge with `cat_sort_uniq`, so sets from many writers merge line by line. `baseline fetch` fetches into
  `refs/notes/archagent-remote` and merges. `baseline push` never forces: a rejected push fetches, merges and
  tries again, 5 times.
- Accepts are not stored in notes; reviewers do not see notes. `check run --accept KEY` accepts one new or worse
  finding for that run. An `Archagent-Accept: KEY` trailer on a commit of the change accepts it when the base's
  `archagent.toml` sets `[check] accept_trailers = true`, so a change cannot turn on its own waiver.
- An accepted finding does not fail the check. It shows with its sources (`--accept`, `Archagent-Accept@<sha>`).
  A `--accept` key that matches nothing gives a notice.

## Consequences

- CI can record the main branch once and reuse it for every branch cut from it.
- Notes do not travel with `git push`; CI must run `baseline push` and `baseline fetch`.
- A new build or a policy change makes old sets unused until someone records again.
- Accepts live in commit messages or CI arguments, both of which reviewers read.
