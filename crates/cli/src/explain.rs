//! `archagent explain`: what a finding means, why it is reported and how to set its level. It reads no repository.

use std::fmt::Write;
use std::process::ExitCode;

use archagent_core::names::{self, Name};
use archagent_core::{Level, config::FILE_NAME};

use crate::print;

pub(crate) fn explain(name: Option<&str>, json: bool) -> anyhow::Result<ExitCode> {
    let found = pick(name);
    if let (true, Some(name)) = (found.is_empty(), name) {
        anyhow::bail!(
            "archagent has no rule or finding `{name}`. `archagent explain` lists them; signatures of your own are \
             in {FILE_NAME}"
        );
    }
    print(json, &found, |found| match found.as_slice() {
        [one] => long(one),
        many => list(many),
    })?;
    Ok(ExitCode::SUCCESS)
}

/// The finding of this name, or those of this rule or group of rules.
pub(crate) fn pick(name: Option<&str>) -> Vec<Name> {
    let mut all = names::all();
    if let Some(name) = name {
        let in_group = |rule: &str| rule.split_once(':').is_some_and(|(group, _)| group == name);
        all.retain(|n| n.name == name || n.rule == name || in_group(n.rule));
    }
    all
}

/// Each rule with its findings below it; a rule with one finding is one line.
pub(crate) fn list(found: &[Name]) -> String {
    let mut out = String::new();
    let mut last = "";
    for n in found {
        if n.name == n.rule {
            let _ = writeln!(out, "{} ({}): {}", n.rule, n.default.as_str(), n.what);
        } else {
            if n.rule != last {
                let about = names::about(n.rule).unwrap_or_default();
                let _ = writeln!(out, "{} ({}): {about}", n.rule, n.default.as_str());
            }
            let _ = writeln!(out, "  {}: {}", n.name, n.what);
        }
        last = n.rule;
    }
    out
}

pub(crate) fn long(n: &Name) -> String {
    let rule = if n.name == n.rule { String::new() } else { format!("{}, ", n.rule) };
    let mut out = format!("{} ({rule}{} by default): {}\n\n{}\n", n.name, n.default.as_str(), n.what, n.why);
    if !n.example.is_empty() {
        out.push_str("\nExample:\n");
        for line in n.example.lines() {
            let _ = writeln!(out, "  {line}");
        }
    }
    if !n.see.is_empty() {
        let _ = writeln!(out, "\nSee {}", n.see);
    }
    let bare = n.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let key = if bare { n.name.to_string() } else { format!("\"{}\"", n.name) };
    let other = if n.default == Level::Off { Level::Warn } else { Level::Off };
    let _ = writeln!(
        out,
        "\nTo change its level in {FILE_NAME}, under [modules] or in a [[view]]:\n  {key} = \"{}\"",
        other.as_str()
    );
    out
}
