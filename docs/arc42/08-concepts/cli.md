# CLI

Grammar: `archagent <noun> <verb> [--param]`.

| Noun | Verbs |
|---|---|
| `init` | (a verb): `[--from <template>] [--list] [--dry-run] [--force] [--exclude <package>] [--target <branch>]` writes `archagent.toml`, asking on a terminal for what is left out (ADR 19) |
| `config` | `show [<path>]`: each effective setting for a path and the file it came from |
| `daemon` | `start`, `stop`, `status` |
| `check` | `run [<range>] [--view] [--extent change\|touched\|global] [--accept <key>]... [--verbose] [--no-daemon]` |
| `findings` | `next [<range>] [--view] [--session] [--extent] [--budget]`, `ack <key>...`, `defer <key>... [--reason]` |
| `events` | `watch [--view]` |
| `session` | `register [--parent] [--client] [--label]`, `end [<id>]`, `list [--all]`, `tree [--all]`, `watch [<id>]` |
| `claim` | `acquire <context:name, layer:name, symbol:path#name or glob> [--reason] [--force]`, `release <id>...`, `list [--all]` |
| `worktree` | `list`, `status`, `conflicts` |
| `merge` | `order` |
| `vector` | `show <path\|view> [--compare]`, `compare <a> [<b>]`, `bisect <a>..<b>` |
| `graph` | `query`, `impact` |
| `term` | `resolve` |
| `place` | `suggest` |
| `baseline` | `record [<rev>]`, `show [<rev>]`, `push [<remote>]`, `fetch [<remote>]` |
| `explain` | (a verb): `[<name>]` says what a finding or rule means, why it is reported and how to set its level; without a name it lists all |
| `module` | `list`, `enable`, `disable` |
| `view` | `open [--name] [--path <glob>]... [--base] [--extent] [--budget] [--raise <module>=<level>]... [--parent] [--session]`, `close [<id>]`, `show <path>`, `tree [--all]` |
| `snapshot` | `list`, `compare <a> [<b>]` |
| `commit` | `report <sha>`, `simulate <sha> --onto <ref>` |
| `hook` | `claude` (reads a hook event from stdin) |
| `lsp`, `mcp` | `serve` |
| `usage` | (none): prints the usage spec |

Every command goes through the repository daemon and starts it when needed. `--no-daemon` or
`ARCHAGENT_NO_DAEMON=1` runs the engine in-process.

`archagent usage` prints a [usage](https://usage.jdx.dev) spec (KDL) with an `effect` (`read` or `write`) on
every command, so agents can tell inspection from change. Completions: `usage generate completion zsh archagent
-f <(archagent usage)`. The spec is `crates/cli/archagent.usage.kdl`; a unit test keeps it equal to the clap
definitions, and `UPDATE_USAGE=1 cargo test -p archagent` rewrites it.

Exit codes: 0 ok, 1 an enforced finding is new or worse, 2 usage or configuration error, 3 no daemon (`daemon status`) or nothing to watch (`session watch`).

Snapshot names and ranges follow `git diff`: `base`, `head`, `staged`, `worktree`, any ref,
`A..B`, `A...B` and `<sha>^!`. See [snapshots.md](snapshots.md).

## Baselines and accepts

`baseline record` stores a commit's findings in `refs/notes/archagent`; `check` reuses them for that commit as base
while the build and `archagent.toml` are the same. `baseline push` and `fetch` share the notes with a remote.

A new or worse finding prints its `key`. `--accept <key>` accepts it for one run. An `Archagent-Accept: <key>`
trailer on a commit of the change accepts it when the base enables trailers:

```toml
[check]
accept_trailers = true
```

See [ADR 16](../../adr/0016-recorded-findings-in-git-notes-and-reviewed-accepts.md).

## Markdown dialects

`markdown:dialect` judges a document by who renders it: an Obsidian vault, an agent (`CLAUDE.md`, `AGENTS.md`,
`SKILL.md`, `llms.txt`), else github.com or plain GFM by the `origin` remote (ADR 17). `archagent.toml` overrides it:

```toml
[[markdown]]
paths = ["docs/**"]
dialect = "github"      # commonmark, gfm, github, obsidian or agent; the only renderer then
allow = ["gfm.table"]   # feature IDs, as findings name them
deny = ["gfm.autolink"] # beats allow
```

The first block that names a `dialect` settles it; `allow` and `deny` add up over every block that matches.

`markdown:links` checks files, anchors, Obsidian wikilinks and the `@path` imports of a `CLAUDE.md`. It is judged when
the work is finished, not before an edit, as the target may be written later.

## Claude Code hooks

The plugin (`plugin/`) brings these hooks, as `"${CLAUDE_PLUGIN_ROOT}/bin/archagent" hook claude`. Without it, put the
same command for six events in `.claude/settings.json`, but not both, or each event runs twice:

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "archagent hook claude" }] }],
    "SubagentStart": [{ "hooks": [{ "type": "command", "command": "archagent hook claude" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "archagent hook claude" }] }],
    "PreToolUse": [{ "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "archagent hook claude" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "archagent hook claude" }] }],
    "SessionEnd": [{ "matcher": "clear|resume", "hooks": [{ "type": "command", "command": "archagent hook claude" }] }]
  }
}
```

- `SessionStart`, `SubagentStart`: a short introduction made from `archagent.toml`. The user gets one line at the session
  start: `archagent: 7 layers, 4 rules must pass, 6 only warn (archagent.toml 1a2b3c4d)`.
- `PreToolUse`: refuses an edit that adds an enforced `layers`, `package-paths` or `markdown:dialect` finding, or,
  where `markdown:structure` is enforced, frontmatter that does not parse. Nothing is written; the reason names the fix. An edit to `archagent.toml` goes to the user with the old and new hash; a run without a user
  refuses it. An edit in another session's claim goes to the user, or is refused (Sessions and claims, milestone 5).
  An edit that would not merge with another session's change of the file is refused.
- `UserPromptSubmit`: keeps the session's custom title and tells the agent which sessions the user let into its
  claims. It answers nothing otherwise.
- `Stop`: checks base → worktree with every rule. Enforced findings that this session was not sent yet keep the agent
  working; each does so once. New findings that only warn, and other sessions' claims that the change met, go to the
  agent once as `additionalContext`: it goes on for one more answer, and nothing is refused. Without a daemon nothing
  records what was told, so those go to the user only. The user gets a note when
  `archagent.toml` differs from the rules the work began with (`git hash-object archagent.toml` starts with the hash
  shown). A file that differs, is broken or is gone gets a second check under those rules. What only that check refuses
  also keeps the agent working, once. `check run` uses the worktree's rules alone.
- `SessionEnd` (`clear`, `resume`): the conversation was left while its process goes on, so its session ends and its
  claims are no longer live. Resuming it opens the session again, claims and all.
- The stop checks the session's directory and every other worktree it edited a file in. What was open in a worktree
  before the first edit there is not held against the agent.
- It also merges each changed file with the other sessions' worktrees and sends a clash back once.
- After a turn with changes the user gets one line per worktree, and the new findings by name (at most 5):

  ```text
  archagent: feature: 2 source files changed, 1 new warning, sent to the agent, 69 from before
    src/shared/b.ts:1  tangled has cognitive complexity 36
  ```

  A finding sent before that is still open is named again, marked `(reported before)`. A turn that changed no source
  file adds nothing. These lines go to the user only and cost the agent no tokens.
- The base is the merge-base with the target branch. When the work is already on that branch, the base is the commit the
  session began at, so a commit or merge to `main` does not hide it. That needs the daemon, which keeps the session.

`hook claude` is one entry and holds no logic. It finds the worktree of the event (the edited file's, else the
session's directory), registers the session and hands the raw event to that worktree's daemon (`hook.claude`). The
daemon makes the answer (`crates/hook`) and the hook prints it. Without a daemon the same code answers in-process, with
no memory of what a session was sent.

### Bootstrap and self-update

## Settings in layers

Behaviour settings (`[claims] on_conflict`, `[delivery] budget`, `[check] accept_trailers`) come from the default, the
user file (`$XDG_CONFIG_HOME/archagent/config.toml`, else `~/.config/archagent/config.toml`), `archagent.toml` and the
environment (`ARCHAGENT_ON_CONFLICT`, `ARCHAGENT_BUDGET`, `ARCHAGENT_ACCEPT_TRAILERS`); the nearest layer that sets a value
wins. The user file takes no rules, and `[update]` (`source`, `branch`, `repo`) is valid in it only. `archagent config show`
prints each value and its layer. `accept_trailers` is read from the base commit's `archagent.toml` alone. A daemon reads the
user file when it loads a repository, so a change reaches it at its next reload. `[setup] suggest_init = false` (user file only) silences the session-start line that suggests `init` in a repository without rules. The plugin launcher and the daemon's update
both read the environment, then the file; the launcher reads `[update]` written as a table or as `update.` keys.

For types (ADR 20), `archagent.toml` names the version (`[types] typescript = "7.1.2"`) and the machine names the binary:
`[types] tsc = ["/path/to/tsc"]` in the user file, one per version, or `ARCHAGENT_TSC`, which then stands alone. A daemon reads that variable from its own environment.

Nothing is installed by hand. `plugin/bin/archagent` runs `$ARCHAGENT_HOME/bin/archagent` (default
`~/.local/share/archagent`). The first time, it downloads the latest GitHub release of `$ARCHAGENT_REPO` (default
`tjagithub/archagent`) with `gh`, which needs a login even for a public repository. It checks the archive against its `.sha256` file and
that the binary reports the tag's version. Without `gh` or a release, it builds `main` of the checkout that holds the
plugin instead.

With `ARCHAGENT_SOURCE` set (a path or a git URL), it builds the branch `$ARCHAGENT_BRANCH` (default `main`) of that
source in a clone of its own, `$ARCHAGENT_HOME/src`, with `cargo build --release` and the log in `build.log`. What the
source has checked out, other branches and uncommitted edits never reach the binary.

`bin/archagent.from` holds where the binary came from: a release tag or a commit. A daemon that runs that binary looks
for something newer when it starts and when a session registers, in the background: the latest release at most once a
day (the mtime of `$ARCHAGENT_HOME/checked`), or the branch head (`git ls-remote`) each time. When it differs, the
daemon downloads and checks it, or fetches and builds it, renames the new binary into place and writes the key. A lock
file lets one daemon update at a time. The card shows `◐ updating archagent to <tag>`, or the failure. The next client
has another build ID and replaces the daemon. A failed tag or commit is not tried again by that daemon. Other binaries
(`cargo run`, tests, an install) never update themselves. `archagent update check` does the same at once, past the
daily limit, and says what it installed.

A `v*` tag runs `.github/workflows/release.yml`: it builds `aarch64-apple-darwin` and `x86_64-unknown-linux-gnu` and
attaches `archagent-<target>.tar.gz` with its `.sha256` to the release. The checksum catches a broken download, not a
forged one. The workflow does not make artifact attestations (`gh attestation verify`) yet; the repository is public, so
it can.

`check run` also holds a changed worktree to the base's rules: findings that fail there and pass here are
reported and fail it. A commit since the base with `Archagent-Accept-Rules: <version>` accepts that version of the
rules; `--accept` accepts single findings.

The hook does nothing outside a git repository or without an `archagent.toml`. Its own errors exit 1, never 2, so they
do not block the agent. Edits made through the shell skip `PreToolUse`. `Stop` checks them in every worktree the
session works in. Another worktree that changed since the session last looked, and where no other open session works,
is checked too: who changed it is not known, so its new findings go to the user alone, once per change. This needs the
daemon, and a session that started with the hook.

## Runtime views

```sh
export ARCHAGENT_VIEW=$(archagent view open --name billing --path 'src/billing/**' --raise layers=enforce)
archagent check run          # through the view: its paths, levels, base, extent and budget
archagent view close         # prints the roll-up; exit 1 when the view fails
```

A view opened inside another (`ARCHAGENT_VIEW` set, or `--parent`) narrows it. A top-level view belongs to the
calling agent's session and closes with it. Views need the daemon. See [views.md](views.md).

`findings next` inside the view sends the findings it has not sent yet, one budget at a time. `findings ack <key>`
or `defer <key>` stops a finding from coming back until it changes; deferred keys go to the parent at close.
