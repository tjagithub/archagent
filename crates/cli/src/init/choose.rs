//! The choices a proposal is made from: the flags, and the answers for those left out.

use archagent_core::init::{self, Proposal, Repository, UserTemplate};

use super::prompt::Ask;
use crate::args::InitArgs;

pub(super) fn choose(
    args: &InitArgs,
    repo: &Repository,
    user: &[UserTemplate],
    default_branch: &str,
    mut ask: Option<&mut dyn Ask>,
) -> anyhow::Result<Proposal> {
    let mut from = args.from.clone();
    if from.is_none()
        && let Some(ask) = ask.as_deref_mut()
    {
        let rows = init::list(user);
        let fits = init::propose(None, repo, user, &args.exclude).map(|p| p.template).ok();
        let start = rows.iter().position(|r| Some(&r.name) == fits.as_ref()).unwrap_or(0);
        let options = rows.iter().map(|r| format!("{}  ({})  {}", r.name, r.source, r.about)).collect();
        from = Some(rows[ask.one("Template", options, start)?].name.clone());
    }
    let mut exclude = args.exclude.clone();
    let mut proposal = init::propose(from.as_deref(), repo, user, &exclude)?;
    if exclude.is_empty()
        && !proposal.packages.is_empty()
        && let Some(ask) = ask.as_deref_mut()
    {
        let names: Vec<String> = proposal.packages.iter().map(|p| p.name.clone()).collect();
        let kept = ask.many("Packages to give a layer", names.clone())?;
        exclude = names.into_iter().enumerate().filter(|(i, _)| !kept.contains(i)).map(|(_, n)| n).collect();
        proposal = init::propose(from.as_deref(), repo, user, &exclude)?;
    }
    let target = match (&args.target, ask) {
        (Some(t), _) => Some(t.clone()),
        (None, Some(ask)) if !proposal.sets_target() => Some(ask.text("Target branch", default_branch)?),
        _ => None,
    };
    Ok(match target {
        Some(t) => proposal.with_target(&t)?,
        None => proposal,
    })
}

#[cfg(test)]
mod tests;
