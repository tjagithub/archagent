# Milestone 8: write scopes

A parent agent gives a subagent the paths it may edit, and the hook holds it to them. It builds on sessions, claims
and `edit.check` (ADR 7, ADR 18). Today claims only protect a session from other sessions ([gaps](gaps.md)).

## Open, to settle in an ADR first

- Who sets a scope, and how a subagent is tied to it. A subagent must not widen its own.
- Refuse or ask, when an edit falls outside.
- Edits through the shell, such as a repo-wide formatter: whether the end of the turn reports them.
- "Test code only" needs levels that see `#[cfg(test)]` modules inside source files ([gaps](gaps.md)).
