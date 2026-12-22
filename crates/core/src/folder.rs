//! `archagent.toml` files of folders: rules for one subtree, which replace the outer files' there (ADR 19).

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::{Config, ConfigError, ContextConfig, LayerConfig, MarkdownConfig, ModuleSetting, ViewConfig};

/// What a folder file may hold. Behaviour (`[claims]`, `[delivery]`, `[check]`), `[repo]` and signatures are the
/// repository's alone, so they are an unknown field here.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FolderFile {
    modules: BTreeMap<String, ModuleSetting>,
    #[serde(rename = "view")]
    views: Vec<ViewConfig>,
    #[serde(rename = "layer")]
    layers: Vec<LayerConfig>,
    #[serde(rename = "context")]
    contexts: Vec<ContextConfig>,
    markdown: Vec<MarkdownConfig>,
}

fn under(dir: &str, globs: &[String]) -> Vec<String> {
    globs.iter().map(|g| format!("{dir}/{g}")).collect()
}

/// Adds the rules of the folder files `(dir, text)` to `config`. Globs become relative to the repository root.
pub fn merge(mut config: Config, folders: &[(String, String)]) -> Result<Config, ConfigError> {
    for (dir, text) in folders {
        let path = format!("{dir}/{}", crate::config::FILE_NAME);
        let file: FolderFile =
            toml::from_str(text).map_err(|cause| ConfigError::Parse { path: path.clone(), cause })?;
        config.folders.push(dir.clone());
        if !file.modules.is_empty() {
            let (name, paths, scope) = (format!("{dir}/"), vec![format!("{dir}/**")], dir.clone());
            config.views.push(ViewConfig { name, paths, scope, modules: file.modules });
        }
        for mut v in file.views {
            (v.name, v.paths) = (format!("{dir}/{}", v.name), under(dir, &v.paths));
            v.scope = dir.clone();
            config.views.push(v);
        }
        for mut l in file.layers {
            (l.paths, l.scope) = (under(dir, &l.paths), dir.clone());
            config.layers.push(l);
        }
        for mut c in file.contexts {
            (c.name, c.paths) = (format!("{dir}:{}", c.name), under(dir, &c.paths));
            c.scope = dir.clone();
            config.contexts.push(c);
        }
        for mut m in file.markdown {
            (m.paths, m.scope) = (under(dir, &m.paths), dir.clone());
            config.markdown.push(m);
        }
    }
    Ok(config)
}

#[cfg(test)]
mod tests;
