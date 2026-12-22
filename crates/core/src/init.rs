//! `archagent init`: a proposed `archagent.toml` from a template and the workspace's packages (ADR 19).

mod detect;
mod repository;
mod templates;

pub use detect::{Kind, Package};
pub use repository::{Repository, UserTemplate};
pub use templates::{BUILT_IN, Builtin};

#[derive(Debug, thiserror::Error)]
pub enum InitError {
    #[error("no template named {0}; archagent init --list names them")]
    Unknown(String),
    #[error("template {name} does not parse as rules: {cause}")]
    Template { name: String, cause: String },
    #[error("no Cargo, pnpm or npm workspace found; name a template with --from ({})", names())]
    NoWorkspace,
    #[error("the workspace has no packages (excluded: {0})")]
    NoPackages(usize),
    #[error("template {0} has its own [repo]; drop --target")]
    TargetSet(String),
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

impl Proposal {
    /// Whether the template chose the target branch itself, with a `[repo]` table.
    pub fn sets_target(&self) -> bool {
        self.text.lines().any(|l| l.trim_start().starts_with("[repo]"))
    }

    /// Writes `[repo] target`, which `main` does not need.
    pub fn with_target(mut self, target: &str) -> Result<Self, InitError> {
        if self.sets_target() {
            return Err(InitError::TargetSet(self.template));
        }
        if target != crate::config::RepoConfig::default().target {
            self.text += &format!("\n[repo]\ntarget = {}\n", quote(target));
        }
        Ok(self)
    }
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

fn header(name: &str) -> String {
    format!("# Written by archagent init from the {name} template. Review it, then commit it.\n")
}

/// Where a template comes from, for `init --list`.
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub source: String,
    pub about: String,
}

/// Every template: the user's first, and the built-in ones they do not hide.
pub fn list(user: &[UserTemplate]) -> Vec<Listed> {
    let mine = user.iter().map(|t| Listed { name: t.name.clone(), source: t.path.clone(), about: String::new() });
    let hidden = |b: &&Builtin| !user.iter().any(|t| t.name == b.name);
    let own = BUILT_IN.iter().filter(hidden).map(|b| Listed {
        name: b.name.into(),
        source: "built in".into(),
        about: b.about.into(),
    });
    mine.chain(own).collect()
}

/// The file `init` would write. `name` picks a built-in template; none picks the one that fits the workspace.
/// Packages named in `exclude` get no section and are no one's dependency.
pub fn propose(
    name: Option<&str>,
    repo: &Repository,
    user: &[UserTemplate],
    exclude: &[String],
) -> Result<Proposal, InitError> {
    if let Some(t) = name.and_then(|n| user.iter().find(|t| t.name == n)) {
        let cause = |e: crate::config::ConfigError| InitError::Template { name: t.name.clone(), cause: e.to_string() };
        crate::Config::parse(&t.text, &t.path).map_err(cause)?;
        let text = format!("{}{}", header(&t.name), t.text);
        return Ok(Proposal { template: t.name.clone(), packages: vec![], text });
    }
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
    let text = format!("{}{}{}", header(builtin.name), builtin.text, sections(&packages));
    Ok(Proposal { template: builtin.name.into(), packages, text })
}

#[cfg(test)]
mod tests;
