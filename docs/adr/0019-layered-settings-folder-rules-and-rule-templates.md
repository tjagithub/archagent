# 19. Layered settings, folder rules and rule templates that `init` copies

- Status: accepted (built)
- Date: 2026-12-12

> In the context of one user who runs archagent in many repositories, and repositories that hold subprojects and folders with rules of their own, facing settings repeated in every `archagent.toml`, one rule set for code, docs and a subproject in another language, repositories without rules where the hook stays silent, and rules that are slow to write by hand, we decided for layered settings where the nearest layer wins (default, user file, repository, folder, environment), folder files that alone judge their subtree, rule templates that `archagent init` copies, and a one-line suggestion in a repository without rules, and neglected a user file that can only tighten, `extends` to home paths, rules applied silently and a full-screen setup UI, to achieve one merge rule for every setting and rules that sit next to the code they judge, accepting that a folder can loosen the repository's rules once the change that does so is reviewed.

## Context

- `archagent.toml` mixes two things: the rules of a repository (layers, contexts, modules, views) and behaviour
  (`[claims] on_conflict`, `[delivery] budget`). A user who wants `deny` everywhere must edit every repository.
- One repository often holds parts that need other rules: `docs/` with looser checks, or a subproject in another
  language (a JS app beside a C# service) with layers of its own. A `[[view]]` (ADR 12) can change levels for a path
  but cannot hold layers, and it keeps a subproject's rules far from its code.
- The update source (`ARCHAGENT_SOURCE`) chooses which binary runs on the machine. A repository must not choose that.
- The agreed rules are the base commit's `archagent.toml`, named by its blob hash (decision log, 2026-12-10). Rules
  that `extends` a file in the home directory would differ per machine, and CI could not read them.
- The hook does nothing without an `archagent.toml`, so a repository without one looks the same as a broken hook.
- Writing the first rules takes reading the layout: which packages exist and what each may import. Cargo and pnpm
  workspaces already declare both.

## Decision

### Layers: the nearest wins

Each setting is read from these layers; a later one replaces an earlier one:

1. the default;
2. the user file, `$XDG_CONFIG_HOME/archagent/config.toml` (default `~/.config/archagent/config.toml`);
3. the repository's `archagent.toml`;
4. for rules, only the nearest `archagent.toml` above the file (a folder's replaces the repository's, below);
5. the environment (`ARCHAGENT_*`), for one run.

- One rule for every setting: the user sets habits, a repository that cares overrides them.
  A user who wants `deny` gets it wherever a repository does not set `on_conflict`.
- Machine settings (`[update] source`, `branch`, `repo`) are read from the user file and the environment only. In
  a repository or folder file they are an error.
- The user file holds behaviour only; a rule section there (`[[layer]]`, `[modules]`) is an error.
- `archagent config show` prints each effective value and the layer it came from. It takes no path: `view show <path>`
  lists the rules for one (changed 2026-12-22).

### Folder files

- A folder's `archagent.toml` uses the same format. Its globs are relative to its folder, and everything it
  declares covers only its subtree: a `[[layer]]` in `services/billing/` cannot name a file outside it.
- A folder file stands alone: no level, view, layer, context or `[[markdown]]` block of an outer file reaches a
  file it covers. What it leaves out takes the default, not the outer value; an empty file means all defaults.
  Behaviour (`[claims]`, `[delivery]`, `[check]`), `[repo]` and signatures stay the repository's.
- A folder file can be lenient, for a library that is used or forked, while the repository stays strict on its own
  code. A dependency across the two has its own risk, so the `coupling` rule warns of each new one, allowed by the layers
  or not. It states the fact, with each side's `layers` level, and offers no fix and no verdict. It sees imports
  only: a link over IPC or a message queue is not its concern.
- An import across the folder's edge
  is judged by the outer file, where the whole folder belongs to one outer layer. A subproject has its own
  architecture inside and is one part of the repository outside.
- A file no language adapter reads stays unchecked; a folder can hold rules for a language before its adapter exists.
- Folder files are rules: the hook asks the user before an edit to any `archagent.toml`, and a change runs under its
  base commit's files. An agent that adds a looser folder file gains nothing in that change; the loosening counts
  after review and merge.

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
2. Prompts only when stdin is a terminal and a flag is missing: template, packages to leave out, the target branch
   (`--target`, written as `[repo] target` unless it is `main`; the answer defaults to `origin/HEAD`).
3. A plugin skill, `/archagent:init`: Claude runs `init --dry-run`, proposes the layers and their reasons, and writes
   the file after the user agrees.

No full-screen TUI: the plugin's card and pane are the live view, and `init` runs once per repository.

## Consequences

- One user file gives the same habits in every repository; CI, which has no user file, gets the repository's values.
- A repository can override a user who wants stricter behaviour: the repository's choice is explicit and reviewed.
- Subprojects and docs carry their own rules, and the rules sit next to the code they judge.
- A folder can loosen the repository's rules. Strict first still holds at the root, and every loosening is a reviewed
  change to an `archagent.toml`.
- The rules version names all rule files, not one blob: the hash covers every `archagent.toml` in the base commit.
- The rules stay in the repository and in review; a template is a starting point, not a dependency.
- Copied templates age: improvements to a template do not reach repositories made from it.
- The update source moves out of the plugin launcher's environment into a file the daemon also reads.
