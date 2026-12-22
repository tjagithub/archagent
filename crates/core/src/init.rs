//! `archagent init`: a proposed `archagent.toml` from a template and the workspace's packages (ADR 19).

mod detect;
mod repository;
mod templates;

pub use detect::{Kind, Package};
pub use repository::Repository;
pub use templates::{BUILT_IN, Builtin};

#[derive(Debug, thiserror::Error)]
pub enum InitError {
    #[error("no template named {0}; archagent init --list names them")]
    Unknown(String),
    #[error("no Cargo, pnpm or npm workspace found; name a template with --from ({})", names())]
    NoWorkspace,
    #[error("the workspace has no packages (excluded: {0})")]
    NoPackages(usize),
}

fn names() -> String {
    BUILT_IN.iter().map(|b| b.name).collect::<Vec<_>>().join(", ")
}

#[derive(Debug)]
pub struct Proposal {
    pub template: String,
    pub packages: Vec<Package>,
    pub text: String,
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// One context and one layer per package; a layer may import the workspace packages it depends on.
fn sections(packages: &[Package]) -> String {
    let mut out = String::new();
    for p in packages {
        let paths = format!("[{}]", quote(&format!("{}/**", p.dir)));
        out += &format!("\n[[context]]\nname = {}\npaths = {paths}\n", quote(&p.name));
        out += &format!("\n[[layer]]\nname = {}\npaths = {paths}\n", quote(&p.name));
        if !p.deps.is_empty() {
            let deps: Vec<String> = p.deps.iter().map(|d| quote(d)).collect();
            out += &format!("may_import = [{}]\n", deps.join(", "));
        }
    }
    out
}

/// The file `init` would write. `name` picks a built-in template; none picks the one that fits the workspace.
/// Packages named in `exclude` get no section and are no one's dependency.
pub fn propose(name: Option<&str>, repo: &Repository, exclude: &[String]) -> Result<Proposal, InitError> {
    let builtin = match name {
        Some(n) => BUILT_IN.iter().find(|b| b.name == n).ok_or_else(|| InitError::Unknown(n.into()))?,
        None => BUILT_IN
            .iter()
            .find(|b| b.kind.is_some_and(|k| detect::is_workspace(k, repo)))
            .ok_or(InitError::NoWorkspace)?,
    };
    let mut packages = Vec::new();
    if let Some(kind) = builtin.kind {
        packages = detect::packages(kind, repo, exclude);
        if packages.is_empty() {
            return Err(InitError::NoPackages(exclude.len()));
        }
    }
    let text = format!(
        "# Written by archagent init from the {} template. Review it, then commit it: rules count from the base commit on.\n{}{}",
        builtin.name,
        builtin.text,
        sections(&packages)
    );
    Ok(Proposal { template: builtin.name.into(), packages, text })
}

#[cfg(test)]
mod tests;
