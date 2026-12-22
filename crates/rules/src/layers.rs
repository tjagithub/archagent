use archagent_core::config::{ConfigError, LayerConfig};
use archagent_core::view::{compile_glob, specificity};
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
        .map(|p| Ok((compile_glob(p, &owner)?, specificity(p))))
        .collect::<Result<_, ConfigError>>()?;
    let deny = config.deny_packages.iter().map(|p| compile_glob(p, &owner)).collect::<Result<_, _>>()?;
    Ok(Layer { config, paths, deny })
}

/// The layers of one folder file, or of the root file when `scope` is empty.
struct Scope<'c> {
    dir: &'c str,
    layers: Vec<Layer<'c>>,
}

fn contains(dir: &str, path: &str) -> bool {
    dir.is_empty() || path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
}

/// The deepest scope that holds `path`, and `other` too when it is given. An import across a folder's edge is
/// judged by the scope outside it, where the whole folder is part of one layer.
fn scope_of<'a, 'c>(scopes: &'a [Scope<'c>], path: &str, other: Option<&str>) -> Option<&'a Scope<'c>> {
    scopes
        .iter()
        .filter(|s| contains(s.dir, path) && other.is_none_or(|o| contains(s.dir, o)))
        .max_by_key(|s| s.dir.len())
}

/// The layer whose matching glob has the longest literal prefix.
fn layer_of<'a, 'c>(layers: &'a [Layer<'c>], path: &str) -> Option<&'a Layer<'c>> {
    layers
        .iter()
        .filter_map(|l| l.paths.iter().filter(|(m, _)| m.is_match(path)).map(|(_, s)| *s).max().map(|s| (s, l)))
        .max_by_key(|(s, _)| *s)
        .map(|(_, l)| l)
}

/// Layers that both sides may import, the importer's own included: where code they share can live.
fn shared<'a>(from: &'a Layer, to: &Layer) -> Vec<&'a str> {
    let open = |n: &&String| **n == to.config.name || to.config.may_import.contains(n);
    std::iter::once(&from.config.name).chain(&from.config.may_import).filter(open).map(String::as_str).collect()
}

/// The key target, message and fix when `path` in layer `from` may not import `target`.
fn violation(layers: &[Layer], from: &Layer, path: &str, target: &Target) -> Option<(String, String, String)> {
    let name = &from.config.name;
    match target {
        Target::File(t) => {
            let to = layer_of(layers, t)?;
            let to_name = &to.config.name;
            if to_name == name || from.config.may_import.contains(to_name) {
                return None;
            }
            let allowed = std::iter::once(name.as_str())
                .chain(from.config.may_import.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(", ");
            Some((
                t.clone(),
                format!("{path} ({name}) imports {t} ({to_name}). Layer {name} may import only: {allowed}"),
                match shared(from, to).join(", ") {
                    homes if homes.is_empty() => {
                        format!("Depend on an interface owned by {name} and implement it in {to_name}.")
                    }
                    homes => format!(
                        "Move the code it needs into a layer that {name} and {to_name} may both import ({homes}), \
                         or depend on an interface owned by {name} and implement it in {to_name}."
                    ),
                },
            ))
        }
        Target::Package(pkg) if from.deny.iter().any(|m| m.is_match(pkg)) => Some((
            format!("package:{pkg}"),
            format!("{path} ({name}) imports package {pkg}, which layer {name} must not use"),
            format!("Move the {pkg} code to an outer layer behind an interface owned by {name}."),
        )),
        Target::Package(_) | Target::Missing(_) | Target::Unresolved => None,
    }
}

#[hotpath::measure]
pub fn check(graph: &Graph, policy: &Policy) -> Result<Vec<Finding>, ConfigError> {
    let mut scopes: Vec<Scope> = Vec::new();
    for config in &policy.config.layers {
        match scopes.iter_mut().find(|s| s.dir == config.scope) {
            Some(s) => s.layers.push(compile(config)?),
            None => scopes.push(Scope { dir: &config.scope, layers: vec![compile(config)?] }),
        }
    }
    if scopes.is_empty() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for (path, edges) in &graph.imports {
        let own = scope_of(&scopes, path, None);
        let eff = policy.effective(MODULE, path);
        if eff.level == Level::Off {
            continue;
        }
        for (target, line) in edges {
            let judge = match target {
                Target::File(t) => scope_of(&scopes, path, Some(t)),
                _ => own,
            };
            let Some(scope) = judge else { continue };
            let Some(from) = layer_of(&scope.layers, path) else { continue };
            let Some((key_target, message, fix)) = violation(&scope.layers, from, path, target) else { continue };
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
