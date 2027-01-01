//! Settings in `archagent.toml` that name nothing. They only warn: the base commit's file is read too, and cannot be
//! corrected before the change that corrects it is merged.

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::config::{FILE_NAME, ModuleSetting, ViewConfig};
use archagent_core::{Policy, names};

use crate::{Notice, modules};

/// Where a view is written. The `[modules]` of a folder file are a view too, named `{dir}/`.
fn place(view: &ViewConfig) -> String {
    match view.name.strip_prefix(&format!("{}/", view.scope)) {
        Some("") => format!("{}/{FILE_NAME} [modules]", view.scope),
        Some(name) => format!("{}/{FILE_NAME} view {name}", view.scope),
        None => format!("{FILE_NAME} view {}", view.name),
    }
}

pub(crate) fn check(policy: &Policy) -> Vec<Notice> {
    let rules = modules(policy);
    let groups = rules.iter().filter_map(|m| m.name.split_once(':')).map(|(group, _)| group);
    let known: BTreeSet<&str> =
        rules.iter().map(|m| m.name.as_str()).chain(groups).chain(names::ids().map(|n| n.0)).collect();
    let unknown = |place: &str, set: &BTreeMap<String, ModuleSetting>| -> Vec<Notice> {
        let names = set.keys().filter(|k| !known.contains(k.as_str()));
        names
            .map(|k| Notice {
                module: k.clone(),
                message: format!(
                    "{place} sets this, but no rule or finding has the name. `archagent explain` lists them"
                ),
            })
            .collect()
    };
    let mut out = unknown(&format!("{FILE_NAME} [modules]"), &policy.config.modules);
    for view in &policy.config.views {
        out.extend(unknown(&place(view), &view.modules));
    }
    out
}

#[cfg(test)]
mod tests;
