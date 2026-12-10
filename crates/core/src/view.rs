use globset::{Glob, GlobMatcher};

use crate::config::{Config, ConfigError, ModuleSetting, ViewConfig};
use crate::level::Level;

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

struct CompiledView {
    config: ViewConfig,
    matchers: Vec<(GlobMatcher, usize)>,
}

/// Config with compiled view globs. Resolves module settings per path.
pub struct Policy {
    pub config: Config,
    views: Vec<CompiledView>,
}

/// Length of the literal prefix of a glob, used to order views from outer to inner.
pub fn specificity(glob: &str) -> usize {
    glob.find(['*', '?', '[', '{']).unwrap_or(glob.len())
}

pub fn compile_glob(glob: &str, owner: &str) -> Result<GlobMatcher, ConfigError> {
    Glob::new(glob).map(|g| g.compile_matcher()).map_err(|source| ConfigError::Glob {
        glob: glob.into(),
        owner: owner.into(),
        source,
    })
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
        Ok(Self { config, views })
    }

    /// Settings for `module` at `path`. A key like `signature:x` also reads the `signature` group.
    pub fn effective(&self, module: &str, path: &str) -> Effective {
        let keys = setting_keys(module);
        let mut out = Effective { level: Level::default_for(module), params: toml::Table::new(), views: Vec::new() };
        apply(&mut out, &keys, |k| self.config.modules.get(k));

        let mut matching: Vec<(usize, &CompiledView)> = self
            .views
            .iter()
            .filter_map(|v| {
                let best = v.matchers.iter().filter(|(m, _)| m.is_match(path)).map(|(_, s)| *s).max();
                best.map(|s| (s, v))
            })
            .collect();
        matching.sort_by_key(|(s, _)| *s);
        for (_, view) in matching {
            if apply(&mut out, &keys, |k| view.config.modules.get(k)) {
                out.views.push(view.config.name.clone());
            }
        }
        out
    }

    pub fn budget(&self) -> usize {
        self.config.delivery.budget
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
mod tests {
    use super::*;

    const TOML: &str = r#"
[modules]
complexity = { level = "enforce", max_cognitive = 15 }
signature = "warn"

[[view]]
name = "legacy"
paths = ["legacy/**"]
complexity = "observe"

[[view]]
name = "domain"
paths = ["src/domain/**"]
complexity = { max_cognitive = 10 }

[[view]]
name = "orders"
paths = ["src/domain/orders/**"]
"signature:conflicting-truth" = "enforce"
"#;

    fn policy() -> Policy {
        Policy::new(Config::parse(TOML, "test").unwrap()).unwrap()
    }

    #[test]
    fn root_settings_apply_outside_views() {
        let e = policy().effective("complexity", "src/app/a.ts");
        assert_eq!(e.level, Level::Enforce);
        assert_eq!(e.param_u32("max_cognitive", 0), 15);
        assert!(e.views.is_empty());
    }

    #[test]
    fn views_lower_levels_and_override_params() {
        let p = policy();
        assert_eq!(p.effective("complexity", "legacy/x.ts").level, Level::Observe);
        let domain = p.effective("complexity", "src/domain/orders/o.ts");
        assert_eq!(domain.level, Level::Enforce);
        assert_eq!(domain.param_u32("max_cognitive", 0), 10);
        assert_eq!(domain.views, vec!["domain"]);
    }

    #[test]
    fn group_key_then_specific_key() {
        let p = policy();
        let other = p.effective("signature:shadowing", "src/domain/orders/o.ts");
        assert_eq!(other.level, Level::Warn);
        let ct = p.effective("signature:conflicting-truth", "src/domain/orders/o.ts");
        assert_eq!(ct.level, Level::Enforce);
        assert_eq!(ct.views, vec!["orders"]);
    }

    #[test]
    fn unconfigured_module_uses_default() {
        assert_eq!(policy().effective("layers", "a.ts").level, Level::Enforce);
        assert_eq!(Policy::new(Config::default()).unwrap().effective("complexity", "a.ts").level, Level::Warn);
    }
}
