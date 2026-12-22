//! `init`: the first `archagent.toml` of a repository, from a template (ADR 19).

use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use archagent_core::config::FILE_NAME;
use archagent_core::init::{self, BUILT_IN, Repository};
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

pub(crate) fn init(dir: &Path, args: &InitArgs, json: bool) -> anyhow::Result<ExitCode> {
    if args.list {
        let rows: Vec<_> =
            BUILT_IN.iter().map(|b| json!({ "name": b.name, "source": "built in", "about": b.about })).collect();
        print(json, &rows, |_| BUILT_IN.iter().map(|b| format!("{}  (built in)  {}\n", b.name, b.about)).collect())?;
        return Ok(ExitCode::SUCCESS);
    }
    let root = Repo::discover(dir, "main")?.root;
    let target = root.join(FILE_NAME);
    if target.exists() && !args.force && !args.dry_run {
        bail!("{} exists; --force replaces it, --dry-run shows what init would write", target.display());
    }
    let files = tracked(&root)?;
    let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
    let proposal = init::propose(args.from.as_deref(), &Repository { files: &files, read: &read }, &args.exclude)?;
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
