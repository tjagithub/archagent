# Milestone 6: user-level setup

Status: planned, ADR 19.

1. The user file `~/.config/archagent/config.toml` with gate, delivery and machine settings and their merge rule;
   `archagent config show` names the layer of each value. `[claims] auto` and `[sessions] auto_name` (milestone 5,
   step 2) land here.
2. `archagent init --dry-run` and `init`: workspace detection (Cargo, pnpm, npm), one context and layer per package,
   `may_import` from declared dependencies; built-in templates `rust-workspace`, `ts-monorepo`, `hexagonal`.
3. User templates in `~/.config/archagent/rules/`, `init --from` and `init --list`.
4. The `SessionStart` line in a repository without rules, and `[setup] suggest_init`.
5. Prompts for missing flags when stdin is a terminal (cliclack or inquire, chosen when built).
6. The plugin skill `/archagent:init`.
