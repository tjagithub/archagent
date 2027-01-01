//! Runtime views: opened by agents per session or task, nested like spans (ADR 12). They narrow paths,
//! set base, extent and budget, and raise levels; only committed `[[view]]` blocks lower one.

use std::collections::BTreeMap;

use globset::GlobMatcher;
use serde::{Deserialize, Serialize};

use crate::config::ConfigError;
use crate::delivery::{Extent, Selection, Summary};
use crate::finding::{Compared, Status};
use crate::level::Level;
use crate::view::compile_glob;

/// What a runtime view sets. Unset fields inherit from the parent view.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewSettings {
    pub name: Option<String>,
    /// Globs; a child's paths narrow its parent's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// The original snapshot, such as a ref or `merge-base(main, head)` grammar; default: the repo base.
    pub base: Option<String>,
    pub extent: Option<Extent>,
    pub budget: Option<usize>,
    /// Finding name, module or group (`signature`) to the least level it has here. Levels only go up.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub raise: BTreeMap<String, Level>,
}

/// What a closed view reports to its parent, like a span's end event.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rollup {
    pub summary: Summary,
    pub fails: bool,
    /// New or worse findings per module.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modules: BTreeMap<String, usize>,
    /// Keys deferred in the view, for the parent to pick up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deferred: Vec<String>,
    /// The check at close failed; the counts are empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Rollup {
    /// From a selection with no budget, so every group is counted.
    pub fn of(sel: &Selection) -> Self {
        let mut modules = BTreeMap::new();
        for g in sel.groups.iter().filter(|g| matches!(g.status, Status::New | Status::Worsened)) {
            *modules.entry(g.module.clone()).or_default() += g.findings.len();
        }
        Rollup { summary: sel.summary.clone(), fails: sel.fails, modules, ..Rollup::default() }
    }
}

/// A chain of runtime views, outermost first, merged.
#[derive(Debug, Default)]
pub struct Resolved {
    /// View IDs, outermost first; added to the `views` of a finding they raise.
    labels: Vec<String>,
    /// The path globs of each view that sets some; a path must match every set.
    paths: Vec<Vec<GlobMatcher>>,
    pub base: Option<String>,
    pub extent: Option<Extent>,
    pub budget: Option<usize>,
    raise: BTreeMap<String, Level>,
}

impl Resolved {
    pub fn new<'a>(chain: impl IntoIterator<Item = (&'a str, &'a ViewSettings)>) -> Result<Self, ConfigError> {
        let mut r = Resolved::default();
        for (id, s) in chain {
            r.labels.push(id.to_string());
            if !s.paths.is_empty() {
                let owner = format!("view {id}");
                r.paths.push(s.paths.iter().map(|p| compile_glob(p, &owner)).collect::<Result<_, _>>()?);
            }
            r.base = s.base.clone().or(r.base);
            r.extent = s.extent.or(r.extent);
            r.budget = s.budget.or(r.budget);
            for (module, level) in &s.raise {
                let floor = r.raise.entry(module.clone()).or_insert(*level);
                *floor = (*floor).max(*level);
            }
        }
        Ok(r)
    }

    pub fn contains(&self, path: &str) -> bool {
        self.paths.iter().all(|set| set.iter().any(|m| m.is_match(path)))
    }

    /// Keeps the findings inside the view and raises their levels.
    pub fn apply(&self, compared: &mut Vec<Compared>) {
        compared.retain(|c| self.contains(&c.finding.path));
        for c in compared.iter_mut() {
            let f = &mut c.finding;
            let group = f.module.split_once(':').map(|(g, _)| g);
            let floor = [Some(f.name.as_str()), Some(f.module.as_str()), group]
                .into_iter()
                .flatten()
                .filter_map(|k| self.raise.get(k))
                .max();
            if let Some(&level) = floor
                && level > f.level
            {
                f.level = level;
                f.views.extend(self.labels.iter().cloned());
            }
        }
    }
}
