//! The findings of rules that need types: each side of a check put to TypeScript's server (ADR 20).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use archagent_core::Finding;
use archagent_core::config::user_file;
use archagent_core::settings::compilers;
use archagent_lang_ts::entries;
use archagent_lang_ts::server::{Layer, Limits, Server, locate};
use archagent_rules::{ANY_CROSSING, Analysis, Boundary, Loose, covered, findings, unavailable, unchecked};
use archagent_snapshot::{Snapshot, Spec};

use crate::{Engine, EngineError, Result};

/// Why a side has no findings.
enum Failure {
    Engine(EngineError),
    Types(String),
}

impl<E: Into<EngineError>> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Engine(e.into())
    }
}

fn types(cause: impl ToString) -> Failure {
    Failure::Types(cause.to_string())
}

/// One snapshot, ready to be typed.
struct Side<'a> {
    snapshot: &'a Snapshot,
    analysis: Analysis,
}

impl Side<'_> {
    fn configs(&self, engine: &Engine) -> Vec<PathBuf> {
        let named = |p: &&String| p.rsplit('/').next() == Some("tsconfig.json");
        self.analysis.files.keys().filter(named).map(|p| engine.repo.root.join(p)).collect()
    }
}

impl Engine {
    /// The type findings of both sides. When types are unavailable, the changed side holds one finding that says why.
    pub(crate) fn typed(
        &self,
        (before, after): (&Snapshot, &Snapshot),
        (original, changed): (&Spec, &Spec),
    ) -> Result<(Vec<Finding>, Vec<Finding>)> {
        let after = Side { snapshot: after, analysis: self.analyze(after)? };
        let paths = covered(&after.analysis, &self.policy);
        let level = paths.iter().filter_map(|p| self.policy.levels(ANY_CROSSING, p)).map(|l| l.strictest()).max();
        let Some(level) = level else { return Ok(Default::default()) };
        let before = Side { snapshot: before, analysis: self.analyze(before)? };
        match self.both(&before, &after, (original, changed)) {
            Ok(found) => Ok(found),
            Err(Failure::Engine(e)) => Err(e),
            Err(Failure::Types(cause)) => Ok((Vec::new(), vec![unavailable(&cause, level)])),
        }
    }

    fn both(
        &self,
        before: &Side,
        after: &Side,
        (original, changed): (&Spec, &Spec),
    ) -> std::result::Result<(Vec<Finding>, Vec<Finding>), Failure> {
        let mut server = self.server()?;
        let old = self.side(&mut server, before, self.layer(original, None)?, before.configs(self))?;
        let plain = self.layer(changed, None)?;
        let mut new = self.side(&mut server, after, plain.clone(), after.configs(self))?;
        // Also under the base's settings, so that a change cannot hide an `any` by loosening them.
        let under = self.layer(changed, Some(original))?;
        if under != plain {
            let known: BTreeSet<String> = new.iter().map(|f| f.key.clone()).collect();
            let strict = self.side(&mut server, after, under, before.configs(self))?;
            // A file the base's settings do not include is new, not unchecked.
            let added =
                strict.into_iter().filter(|f| !known.contains(&f.key) && f.symbol.as_deref() != Some("project"));
            new.extend(added);
        }
        Ok((old, new))
    }

    /// A server of this check's own; it stops when dropped.
    fn server(&self) -> std::result::Result<Server, Failure> {
        let version = self.policy.config.types.typescript.as_deref();
        let version = version.ok_or_else(|| types("archagent.toml has no [types] typescript version"))?;
        if let Some((manifest, name)) = self.missing_packages()?.first() {
            return Err(types(format!("{manifest} declares `{name}`, which is not installed")));
        }
        let user = user_file()?;
        let candidates = compilers(&user.types, std::env::var_os("ARCHAGENT_TSC").map(PathBuf::from)).value;
        let worktrees: Vec<PathBuf> = self.repo.worktrees()?.into_iter().map(|w| w.root).collect();
        let limits = Limits::default();
        let binary = locate(&candidates, version, &worktrees, limits.time).map_err(types)?;
        Server::start(&binary, &self.repo.root, limits).map_err(types)
    }

    fn side(
        &self,
        server: &mut Server,
        side: &Side,
        layer: Layer,
        configs: Vec<PathBuf>,
    ) -> std::result::Result<Vec<Finding>, Failure> {
        let paths = covered(&side.analysis, &self.policy);
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let mut texts = BTreeMap::new();
        self.repo.contents(side.snapshot, &paths, &mut |path, _, text| {
            texts.insert(path.to_string(), text.to_string());
        })?;
        let boundary = Boundary::new(&side.analysis, &self.policy)?;
        let opened = server.open(&configs, &layer).map_err(types)?;
        let mut out = Vec::new();
        for (path, text) in &texts {
            let file = self.repo.root.join(path);
            let Some(project) = server.project_of(&opened, &file).map_err(types)? else {
                out.extend(unchecked(path, &self.policy));
                continue;
            };
            let asked: Vec<_> = entries(path, text).into_iter().filter(|e| boundary.crosses(path, e)).collect();
            let positions: Vec<u32> = asked.iter().map(|e| e.position).collect();
            let judged = server.looseness(&opened, project, &file, &positions).map_err(types)?;
            let loose: Vec<Loose> = asked
                .iter()
                .zip(judged)
                .filter(|(_, l)| l.any || l.returns_any)
                .map(|(entry, l)| Loose { entry, returns: l.returns_any })
                .collect();
            out.extend(findings(path, &loose, &self.policy));
        }
        server.release(opened).map_err(types)?;
        Ok(out)
    }
}
