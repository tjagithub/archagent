use archagent_core::config::{ConfigError, LayerConfig};
use archagent_core::view::compile_glob;
use archagent_core::{Finding, Level, Policy};
use globset::GlobMatcher;

use crate::Target;
use crate::graph::Graph;

const MODULE: &str = "layers";

struct Layer<'c> {
    config: &'c LayerConfig,
    paths: Vec<(GlobMatcher, usize)>,
    deny: Vec<GlobMatcher>,
}

fn compile(config: &LayerConfig) -> Result<Layer<'_>, ConfigError> {
    let owner = format!("layer {}", config.name);
    let paths = config
        .paths
        .iter()
        .map(|p| Ok((compile_glob(p, &owner)?, p.find(['*', '?', '[', '{']).unwrap_or(p.len()))))
        .collect::<Result<_, ConfigError>>()?;
    let deny = config.deny_packages.iter().map(|p| compile_glob(p, &owner)).collect::<Result<_, _>>()?;
    Ok(Layer { config, paths, deny })
}

/// The layer whose matching glob has the longest literal prefix.
fn layer_of<'a, 'c>(layers: &'a [Layer<'c>], path: &str) -> Option<&'a Layer<'c>> {
    layers
        .iter()
        .filter_map(|l| l.paths.iter().filter(|(m, _)| m.is_match(path)).map(|(_, s)| *s).max().map(|s| (s, l)))
        .max_by_key(|(s, _)| *s)
        .map(|(_, l)| l)
}

pub fn check(graph: &Graph, policy: &Policy) -> Result<Vec<Finding>, ConfigError> {
    let layers = policy.config.layers.iter().map(compile).collect::<Result<Vec<_>, _>>()?;
    if layers.is_empty() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for (path, edges) in &graph.imports {
        let Some(from) = layer_of(&layers, path) else { continue };
        let eff = policy.effective(MODULE, path, Level::Warn);
        if eff.level == Level::Off {
            continue;
        }
        let name = &from.config.name;
        for (target, line) in edges {
            let (key_target, message, fix) = match target {
                Target::File(t) => {
                    let Some(to) = layer_of(&layers, t) else { continue };
                    let to_name = &to.config.name;
                    if to_name == name || from.config.may_import.contains(to_name) {
                        continue;
                    }
                    let allowed = std::iter::once(name.as_str())
                        .chain(from.config.may_import.iter().map(String::as_str))
                        .collect::<Vec<_>>()
                        .join(", ");
                    (
                        t.clone(),
                        format!("{path} ({name}) imports {t} ({to_name}). Layer {name} may import only: {allowed}"),
                        format!("Depend on an interface owned by {name} and implement it in {to_name}."),
                    )
                }
                Target::Package(pkg) => {
                    if !from.deny.iter().any(|m| m.is_match(pkg)) {
                        continue;
                    }
                    (
                        format!("package:{pkg}"),
                        format!("{path} ({name}) imports package {pkg}, which layer {name} must not use"),
                        format!("Move the {pkg} code to an outer layer behind an interface owned by {name}."),
                    )
                }
                Target::Unresolved => continue,
            };
            out.push(Finding {
                module: MODULE.into(),
                key: format!("{MODULE}:{path}:{key_target}"),
                path: path.clone(),
                line: *line,
                symbol: None,
                message,
                fix: Some(fix),
                metric: None,
                related: vec![],
                level: eff.level,
                views: eff.views.clone(),
            });
        }
    }
    Ok(out)
}
