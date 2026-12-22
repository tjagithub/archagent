# Milestone 6: layered settings, folder rules and `init`

Status: in progress, ADR 19. Steps 1 to 7 are built, but for `[sessions] auto_name`, the launcher reading the user file, and `config show <path>` with folder layers.

1. Layers, nearest wins: default, user file `~/.config/archagent/config.toml`, repository, folders, environment.
   Machine settings from the user file and env only. `archagent config show [<path>]` names each value's file.
   `[sessions] auto_name` (milestone 5, step 2) lands here.
2. Built: folder `archagent.toml` files: globs relative to the folder, rules scoped to its subtree, imports across its
   edge judged by the outer file. The hook's rules prompt and the rules version cover every `archagent.toml`.
3. Built: `archagent init --dry-run` and `init`: workspace detection (Cargo, pnpm, npm), one context and layer per package,
   `may_import` from declared dependencies; built-in templates `rust-workspace`, `ts-monorepo`, `hexagonal`.
4. Built: user templates in `~/.config/archagent/rules/`, `init --from` and `init --list`.
5. Built: the `SessionStart` line in a repository without rules, and `[setup] suggest_init`.
6. Built: prompts (`inquire`) for the template, the packages and `--target` when stdin is a terminal and the flag is missing.
7. Built: the plugin skill `/archagent:init`.
