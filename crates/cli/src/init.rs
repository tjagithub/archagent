//! `init`: the first `archagent.toml` of a repository, from a template (ADR 19).

mod choose;
mod prompt;

use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use archagent_core::config::FILE_NAME;
use archagent_core::init::{self, Repository, UserTemplate};
use archagent_core::settings::templates_dir;
use archagent_snapshot::{Repo, Spec};
use serde_json::json;

use crate::args::InitArgs;
use crate::print;

const MANIFESTS: [&str; 3] = ["Cargo.toml", "package.json", "pnpm-workspace.yaml"];

fn tracked(root: &Path) -> anyhow::Result<Vec<String>> {
    let repo = Repo::discover(root, "main")?;
    let keep = |p: &str| MANIFESTS.iter().any(|m| p.rsplit('/').next() == Some(m));
    Ok(repo.snapshot(&Spec::Worktree, &keep)?.files.into_keys().collect())
}

/// The `<name>.toml` files of the user's rules folder, sorted by name; no folder means none.
fn user_templates() -> anyhow::Result<Vec<UserTemplate>> {
    let Some(dir) = templates_dir() else { return Ok(vec![]) };
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(vec![]) };
    let mut found = Vec::new();
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let (Some(name), Some("toml")) = (path.file_stem(), path.extension().and_then(|e| e.to_str())) else {
            continue;
        };
        let text = std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        found.push(UserTemplate { name: name.to_string_lossy().into(), path: path.display().to_string(), text });
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

pub(crate) fn init(dir: &Path, args: &InitArgs, json: bool) -> anyhow::Result<ExitCode> {
    let user = user_templates()?;
    if args.list {
        let rows = init::list(&user);
        let as_json: Vec<_> =
            rows.iter().map(|l| json!({ "name": l.name, "source": l.source, "about": l.about })).collect();
        print(json, &as_json, |_| rows.iter().map(|l| format!("{}  ({})  {}\n", l.name, l.source, l.about)).collect())?;
        return Ok(ExitCode::SUCCESS);
    }
    let repo = Repo::discover(dir, "main")?;
    let branch = repo.default_branch().unwrap_or_else(|| "main".into());
    let root = repo.root;
    let target = root.join(FILE_NAME);
    if target.exists() && !args.force && !args.dry_run {
        bail!("{} exists; --force replaces it, --dry-run shows what init would write", target.display());
    }
    let files = tracked(&root)?;
    let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
    let mut terminal = prompt::terminal().filter(|_| !json);
    let ask = terminal.as_mut().map(|t| t as &mut dyn prompt::Ask);
    let proposal = choose::choose(args, &Repository { files: &files, read: &read }, &user, &branch, ask)?;
    if args.dry_run {
        print(json, &json!({ "template": proposal.template, "text": proposal.text }), |_| proposal.text.clone())?;
        return Ok(ExitCode::SUCCESS);
    }
    std::fs::write(&target, &proposal.text).with_context(|| format!("write {}", target.display()))?;
    let packages = proposal.packages.len();
    print(json, &json!({ "path": target, "template": proposal.template, "packages": packages }), |_| {
        format!(
            "wrote {} from {} ({packages} packages)\nNext: review it and commit it; the rules count from the base commit on.\n",
            target.display(),
            proposal.template
        )
    })?;
    Ok(ExitCode::SUCCESS)
}
