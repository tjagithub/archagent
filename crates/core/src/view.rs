use globset::GlobMatcher;

use crate::config::{Config, ConfigError, ModuleSetting, ViewConfig};
pub use crate::glob::compile_glob;
use crate::level::Level;
use crate::markdown::Dialects;
use crate::names;
use crate::scope;

/// The module settings that apply to one path, after merging views.
#[derive(Debug, Clone, PartialEq)]
pub struct Effective {
    pub level: Level,
    pub params: toml::Table,
    /// Views applied, outermost first.
    pub views: Vec<String>,
}

impl Effective {
    pub fn param_u32(&self, key: &str, default: u32) -> u32 {
        self.params.get(key).and_then(toml::Value::as_integer).and_then(|v| u32::try_from(v).ok()).unwrap_or(default)
    }
}

/// The settings of one rule at one path, and those of its findings that are set by name.
pub struct Levels {
    rule: Effective,
    names: Vec<(&'static str, Effective)>,
}

impl Levels {
    /// The settings for a finding of this name; `None` where it is off.
    pub fn of(&self, name: &str) -> Option<&Effective> {
        let named = self.names.iter().find(|(n, _)| *n == name);
        Some(named.map_or(&self.rule, |(_, e)| e)).filter(|e| e.level != Level::Off)
    }

    pub fn strictest(&self) -> Level {
        self.names.iter().map(|(_, e)| e.level).fold(self.rule.level, Level::max)
    }
}

struct CompiledView {
    config: ViewConfig,
    matchers: Vec<(GlobMatcher, usize)>,
}

/// Config with compiled view globs. Resolves module settings per path.
pub struct Policy {
    pub config: Config,
    views: Vec<CompiledView>,
    /// The finding names that the config sets, each with its rule.
    named: Vec<(&'static str, &'static str)>,
    pub dialects: Dialects,
}

/// Length of the literal prefix of a glob, used to order views from outer to inner.
pub fn specificity(glob: &str) -> usize {
    glob.find(['*', '?', '[', '{']).unwrap_or(glob.len())
}

impl Policy {
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        let mut views = Vec::new();
        for view in &config.views {
            let owner = format!("view {}", view.name);
            let matchers = view
                .paths
                .iter()
                .map(|p| Ok((compile_glob(p, &owner)?, specificity(p))))
                .collect::<Result<_, ConfigError>>()?;
            views.push(CompiledView { config: view.clone(), matchers });
        }
        let dialects = Dialects::new(&config.markdown)?.within(&config.folders);
        let set = |id: &str| config.modules.contains_key(id) || config.views.iter().any(|v| v.modules.contains_key(id));
        let named = names::ids().filter(|(id, rule)| id != rule && set(id)).collect();
        Ok(Self { config, views, named, dialects })
    }

    /// Settings for `module` at `path`. A key like `signature:x` also reads the `signature` group.
    pub fn effective(&self, module: &str, path: &str) -> Effective {
        self.resolve(module, &setting_keys(module), path)
    }

    /// Settings for the findings of `rule` at `path`, where a name beats its rule; `None` where all are off.
    pub fn levels(&self, rule: &str, path: &str) -> Option<Levels> {
        let names = self.named.iter().filter(|(_, r)| *r == rule).map(|(id, _)| (*id, self.by_name(rule, id, path)));
        let levels = Levels { rule: self.effective(rule, path), names: names.collect() };
        (levels.strictest() != Level::Off).then_some(levels)
    }

    /// Each finding name that the config sets, with its rule and its settings at `path`.
    pub fn named(&self, path: &str) -> Vec<(&'static str, &'static str, Effective)> {
        self.named.iter().map(|(id, rule)| (*id, *rule, self.by_name(rule, id, path))).collect()
    }

    fn by_name(&self, rule: &str, name: &str, path: &str) -> Effective {
        let mut keys = setting_keys(rule);
        keys.push(name);
        self.resolve(rule, &keys, path)
    }

    /// Applies each of `keys` in turn at the root and then in every view, outermost first.
    fn resolve(&self, module: &str, keys: &[&str], path: &str) -> Effective {
        let mut out = Effective { level: Level::default_for(module), params: toml::Table::new(), views: Vec::new() };
        let owner = scope::owner(&self.config.folders, path);
        if owner.is_empty() {
            apply(&mut out, keys, |k| self.config.modules.get(k));
        }

        let mut matching: Vec<(usize, &CompiledView)> = self
            .views
            .iter()
            .filter(|v| v.config.scope == owner)
            .filter_map(|v| {
                let best = v.matchers.iter().filter(|(m, _)| m.is_match(path)).map(|(_, s)| *s).max();
                best.map(|s| (s, v))
            })
            .collect();
        matching.sort_by_key(|(s, _)| *s);
        for (_, view) in matching {
            if apply(&mut out, keys, |k| view.config.modules.get(k)) {
                out.views.push(view.config.name.clone());
            }
        }
        out
    }

    pub fn budget(&self) -> usize {
        self.config.budget().value
    }
}

fn setting_keys(module: &str) -> Vec<&str> {
    match module.split_once(':') {
        Some((group, _)) => vec![group, module],
        None => vec![module],
    }
}

fn apply<'a>(out: &mut Effective, keys: &[&str], get: impl Fn(&str) -> Option<&'a ModuleSetting>) -> bool {
    let mut applied = false;
    for setting in keys.iter().filter_map(|k| get(k)) {
        applied = true;
        if let Some(level) = setting.level() {
            out.level = level;
        }
        if let Some(params) = setting.params() {
            for (k, v) in params {
                out.params.insert(k.clone(), v.clone());
            }
        }
    }
    applied
}

#[cfg(test)]
mod tests;
