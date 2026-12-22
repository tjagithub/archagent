---
name: init
description: Propose the first archagent.toml of a repository, explain its layers and write it once the user agrees. Use when the user asks to set up archagent or its architecture rules in a repository.
---

# Set up archagent rules

Nothing is written until the user agrees: `archagent.toml` is their decision.

1. Run `archagent init --dry-run` in the repository. `archagent init --list` names the templates, for `--from <name>`.
   With no workspace to detect, ask which template fits, or propose layers from the folders you read.
2. Tell the user the layers, what each may import, and why: the declared dependencies or the folder names.
   Name the packages you would leave out (`--exclude <package>`, repeat for more), such as examples and fixtures.
3. If the branch that changes are compared with is not `main`, add `--target <branch>`.
4. If `archagent.toml` exists, show what would change. Replacing it takes `--force`.
5. After the user agrees, run the same command without `--dry-run`. Make changes they asked for by editing the file.
6. Run `archagent check run`, report its findings, and ask the user to commit the file: the rules count from the
   base commit on.

If `init` is not a known command, the installed binary is too old: `archagent update check` updates it.
