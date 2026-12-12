# 19. User-level setup: a behaviour file and rule templates that `init` copies

- Status: accepted (not built; milestone 6)
- Date: 2026-12-12

> In the context of one user who runs archagent in many repositories, facing settings repeated in every `archagent.toml`, repositories without rules where the hook stays silent, and rules that are slow to write by hand, we decided for a user file for behaviour that can only make a gate stricter, rule templates that `archagent init` copies into the repository, and a one-line suggestion in a repository without rules, and neglected `extends` to home paths, rules applied silently and a full-screen setup UI, to achieve the same habits in every repository with rules that stay in the repository, accepting a merge rule per setting and templates that age once copied.

## Context

- `archagent.toml` mixes two things: the rules of a repository (layers, contexts, modules, views) and behaviour
  (`[claims] on_conflict`, `[delivery] budget`). A user who wants `deny` everywhere must edit every repository.
- Some behaviour belongs to the user and never to a repository: naming sessions through `sessionTitle` changes the
  user's session list (ADR 18), and the update source (`ARCHAGENT_SOURCE`) chooses which binary runs on the machine.
  A repository must not choose that.
- The agreed rules are the base commit's `archagent.toml`, named by its blob hash (decision log, 2026-12-10). Rules
  that `extends` a file in the home directory would differ per machine, and CI could not read them.
- The hook does nothing without an `archagent.toml`, so a repository without one looks the same as a broken hook.
- Writing the first rules takes reading the layout: which packages exist and what each may import. Cargo and pnpm
  workspaces already declare both.

## Decision

### The user file

`$XDG_CONFIG_HOME/archagent/config.toml` (default `~/.config/archagent/config.toml`) holds behaviour only. It uses
the section names of `archagent.toml`; a rule section there (`[[layer]]`, `[modules]`) is an error. Settings are of
three kinds:

| Kind | Settings | Where | Merge |
|---|---|---|---|
| gate | `[claims] on_conflict`, `[claims] auto` (first-edit claims, default on) | env, user, repo | the strictest value wins: `deny` over `ask`, on over off |
| delivery | `[delivery] budget`, `[sessions] auto_name` (default off), `[card] toasts`, `[setup] suggest_init` | env, user, repo | the first that sets it: env, user, repo, default |
| machine | `[update] source`, `branch`, `repo` | env, user | the first that sets it; in `archagent.toml` it is an error |

- A gate decides what is refused, so the user file and the environment can only tighten it. A repository that
  allows `ask` still gets `deny` from a user who wants it; a user cannot loosen a repository's `deny`.
- A delivery setting changes what is said, not what passes, so the user's value replaces the repository's.
- The existing `ARCHAGENT_*` variables keep their names and become the env layer of the table.
- `archagent config show` prints each effective value and the layer it came from.

### Rule templates

- `archagent init` writes `archagent.toml` from a template. Built in: `rust-workspace`, `ts-monorepo`, `hexagonal`.
  `~/.config/archagent/rules/<name>.toml` adds templates; a user template hides a built-in one of the same name.
  `init --list` names each template and where it comes from.
- `init --from <name>` copies: the written file never refers to the template. A later change to the template reaches
  a repository only through another `init` and a review of the diff.
- `init` reads Cargo workspace members and pnpm or npm workspaces. Each package becomes a `[[context]]` and a
  `[[layer]]` whose `may_import` is the workspace packages it declares as dependencies. The first check then passes,
  and every new edge between packages is a finding.
- `init` refuses to replace an `archagent.toml` without `--force`. It ends with the next step: commit the file, as
  the rules count from the base commit on.
- `init` is a top-level verb, an exception to ADR 14 beside `usage`: every tool spells it that way.

### A repository without rules

- In a git repository without `archagent.toml`, `SessionStart` gives the user one line:
  `archagent: no rules here; archagent init --dry-run proposes some`. Nothing is applied. `[setup] suggest_init =
  false` turns the line off.

### Interface

1. Flags and `--dry-run` (prints the file it would write) come first, so agents and scripts can run `init`.
2. Prompts only when stdin is a terminal and a flag is missing: template, packages to leave out, the target branch.
3. A plugin skill, `/archagent:init`: Claude runs `init --dry-run`, proposes the layers and their reasons, and writes
   the file after the user agrees.

No full-screen TUI: the plugin's card and pane are the live view, and `init` runs once per repository.

## Consequences

- One user file gives the same claims and delivery habits in every repository, and CI, which has no user file,
  still gets the repository's gates.
- The rules stay in the repository and in review; a template is a starting point, not a dependency.
- Each setting needs a kind and, for a gate, an order of strictness. A new gate setting cannot ship without one.
- Copied templates age: improvements to a template do not reach repositories made from it.
- The update source moves out of the plugin launcher's environment into a file the daemon also reads.
