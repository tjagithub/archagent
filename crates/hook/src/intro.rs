//! What an agent is told when its session starts: the layers, the rules and how findings arrive.
//! Made from `archagent.toml` each time, as statements: Claude Code distrusts hook text that gives orders.

use std::fmt::Write;

use archagent_core::config::{Config, FILE_NAME};
use archagent_core::{Level, names};
use archagent_engine::{GATED, ModuleInfo};

use crate::text::count;

fn layers(out: &mut String, config: &Config) {
    if config.layers.is_empty() {
        return;
    }
    out.push_str("\nLayers, and what each may import besides itself:\n");
    for l in &config.layers {
        let may = if l.may_import.is_empty() { "nothing".into() } else { l.may_import.join(", ") };
        let _ = write!(out, "- {} ({}): {may}", l.name, l.paths.join(", "));
        if !l.deny_packages.is_empty() {
            let _ = write!(out, "; never the packages {}", l.deny_packages.join(", "));
        }
        out.push('\n');
    }
}

fn rules(out: &mut String, modules: &[ModuleInfo]) {
    for (level, title) in [(Level::Enforce, "Rules that must pass"), (Level::Warn, "Rules that only warn")] {
        let active: Vec<_> = modules.iter().filter(|m| m.level == level && m.inactive.is_none()).collect();
        if active.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n{title}:");
        for m in active {
            let _ = writeln!(out, "- {}: {}", m.name, m.about);
        }
    }
}

/// The findings that `[modules]` sets to a level by their own name.
fn named(out: &mut String, config: &Config) {
    let set = names::ids().filter(|(id, rule)| id != rule).filter_map(|(id, _)| {
        let level = config.modules.get(id)?.level()?;
        Some(format!("{id} ({})", level.as_str()))
    });
    let set: Vec<String> = set.collect();
    if !set.is_empty() {
        let _ = writeln!(out, "\nFindings with a level of their own, whatever their rule has: {}.", set.join(", "));
    }
}

/// What the user sees when the session starts.
pub(crate) fn line(config: &Config, modules: &[ModuleInfo], sha: &str) -> String {
    let at = |level| modules.iter().filter(|m| m.level == level && m.inactive.is_none()).count();
    let (pass, warn) = (count(at(Level::Enforce), "rule"), at(Level::Warn));
    let layers = count(config.layers.len(), "layer");
    format!("archagent: {layers}, {pass} must pass, {warn} only warn ({FILE_NAME} {sha})")
}

pub(crate) fn text(config: &Config, modules: &[ModuleInfo], sha: &str) -> String {
    let mut out =
        format!("archagent checks the architecture of this repository. Its rules are in {FILE_NAME} ({sha}).\n");
    layers(&mut out, config);
    rules(&mut out, modules);
    named(&mut out, config);
    if !config.views.is_empty() {
        let views: Vec<String> = config.views.iter().map(|v| format!("{} ({})", v.name, v.paths.join(", "))).collect();
        let _ = writeln!(out, "\nSome paths have other levels: {}.", views.join("; "));
    }
    let gated: Vec<&str> = modules
        .iter()
        .filter(|m| GATED.contains(&m.name.as_str()) && m.inactive.is_none())
        .map(|m| m.name.as_str())
        .collect();
    let _ = write!(
        out,
        "\nHow findings arrive:\n\
         - An edit that breaks {} where that must pass is refused before it is written. The refusal names a fix; \
         the task goes on with that fix.\n\
         - The other rules run when the work is finished. Only new or worse findings count.\n\
         - A finding reads `path:line  what is wrong [name]`, then `see` (the other places), `fix` and `key` (its ID). \
         `archagent explain NAME` says why.\n\
         - Where `see` lists other places with the same cause, choose a fix with them in mind. Old ones may stay.\n\
         - A change to {FILE_NAME} is the user's decision.\n\
         `archagent check run` checks the current change. `archagent view show PATH` lists the rules for one path.\n",
        gated.join(" or ")
    );
    out
}

#[cfg(test)]
mod tests;
