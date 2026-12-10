use std::collections::BTreeMap;

use archagent_core::config::SignatureConfig;
use archagent_core::finding::Location;
use archagent_core::{Finding, Level, Policy};

use crate::axes::{self, DefRef, THRESHOLD, normalize_name};
use crate::graph::Graph;
use crate::{Analysis, Notice};

fn sig(name: &str, same: &[&str], differ: &[&str], fix: &str) -> SignatureConfig {
    SignatureConfig {
        name: name.into(),
        same: same.iter().map(|s| s.to_string()).collect(),
        differ: differ.iter().map(|s| s.to_string()).collect(),
        fix: Some(fix.into()),
    }
}

fn defaults() -> Vec<SignatureConfig> {
    vec![
        sig(
            "conflicting-truth",
            &["name", "exact-name", "scope", "kind", "fixed"],
            &["value"],
            "Import and reuse {a}, or rename this if it is a different concept.",
        ),
        sig("duplicate-definition", &["name", "scope", "kind", "value"], &[], "Remove this definition and import {a}."),
        sig(
            "shadowing",
            &["name", "exact-name", "visible-name", "namespace"],
            &["kind"],
            "Rename one of them: the same name has two meanings here.",
        ),
        sig(
            "homonym",
            &["name", "exact-name", "exported", "context", "namespace"],
            &["file", "members"],
            "Give one of them its own name, or reuse {a}. If both names are right, put them in separate [[context]] blocks.",
        ),
    ]
}

/// Built-in signatures, replaced or extended by `[[signature]]` blocks with the same name.
pub fn effective_signatures(policy: &Policy) -> Vec<SignatureConfig> {
    let mut out = defaults();
    for s in &policy.config.signatures {
        match out.iter_mut().find(|d| d.name == s.name) {
            Some(d) => *d = s.clone(),
            None => out.push(s.clone()),
        }
    }
    out
}

/// What a signature reports.
pub fn about(sig: &SignatureConfig) -> String {
    match sig.name.as_str() {
        "conflicting-truth" => "one constant with two values".into(),
        "duplicate-definition" => "the same definition written twice".into(),
        "shadowing" => "a name that hides another with a different meaning".into(),
        "homonym" => "one exported name for two different things in a context".into(),
        _ => format!("definitions with the same {}", sig.same.join(", ")),
    }
}

pub fn missing_axes(sig: &SignatureConfig) -> Vec<String> {
    let mut missing: Vec<String> =
        sig.same.iter().chain(&sig.differ).filter(|a| axes::find(a).is_none()).cloned().collect();
    missing.dedup();
    missing
}

fn blocking_key(sig: &SignatureConfig) -> Option<&'static str> {
    ["name", "value"].into_iter().find(|k| sig.same.iter().any(|s| s == k))
}

fn key_of(d: DefRef, axis: &str) -> Option<String> {
    match axis {
        "name" => Some(normalize_name(&d.def.name)),
        _ => d.def.value.clone(),
    }
}

fn matches(sig: &SignatureConfig, a: DefRef, b: DefRef, graph: &Graph) -> bool {
    let sim = |name: &str| axes::find(name).and_then(|ax| ax.similarity(a, b, graph));
    sig.same.iter().all(|s| sim(s).is_some_and(|v| v >= THRESHOLD))
        && sig.differ.iter().all(|s| sim(s).is_some_and(|v| v < THRESHOLD))
}

/// Puts the definition that can see the other one second.
fn orient<'a>(a: DefRef<'a>, b: DefRef<'a>, graph: &Graph) -> (DefRef<'a>, DefRef<'a>) {
    let b_later = if graph.imports_file(b.path, a.path) {
        true
    } else if graph.imports_file(a.path, b.path) {
        false
    } else if a.path == b.path {
        b.def.line >= a.def.line
    } else {
        b.path > a.path
    };
    if b_later { (a, b) } else { (b, a) }
}

fn finding(sig: &SignatureConfig, a: DefRef, b: DefRef, policy: &Policy) -> Option<Finding> {
    let module = format!("signature:{}", sig.name);
    let eff = policy.effective(&module, b.path);
    if eff.level == Level::Off {
        return None;
    }
    let differs: Vec<String> = sig
        .differ
        .iter()
        .map(|d| match axes::find(d).and_then(|ax| ax.describe(a, b)) {
            Some(desc) => format!("{d} ({desc})"),
            None => d.clone(),
        })
        .collect();
    let mut message = format!(
        "{} overlaps {} from {}:{} [{}]. Same: {}.",
        b.def.name,
        a.def.name,
        a.path,
        a.def.line,
        sig.name,
        sig.same.join(", ")
    );
    if !differs.is_empty() {
        message.push_str(&format!(" Differs: {}.", differs.join(", ")));
    }
    let a_ref = format!("{} from {}", a.def.name, a.path);
    Some(Finding {
        key: format!("{module}:{}:{}:{}:{}", b.path, b.def.name, a.path, a.def.name),
        module,
        path: b.path.into(),
        line: b.def.line,
        symbol: Some(b.def.name.clone()),
        message,
        fix: sig.fix.as_ref().map(|f| f.replace("{a}", &a_ref)),
        metric: None,
        related: vec![Location { path: a.path.into(), line: a.def.line, note: Some("overlapping definition".into()) }],
        level: eff.level,
        views: eff.views,
    })
}

#[hotpath::measure]
pub fn check(analysis: &Analysis, graph: &Graph, policy: &Policy) -> (Vec<Finding>, Vec<Notice>) {
    let defs: Vec<DefRef> = analysis
        .files
        .iter()
        .flat_map(|(path, facts)| facts.defs.iter().map(move |def| DefRef { path, def }))
        .collect();
    let (mut findings, mut notices) = (Vec::new(), Vec::new());
    for sig in effective_signatures(policy) {
        let module = format!("signature:{}", sig.name);
        let missing = missing_axes(&sig);
        if !missing.is_empty() {
            let message = format!("disabled: needs unavailable axes {}", missing.join(", "));
            notices.push(Notice { module, message });
            continue;
        }
        let Some(block) = blocking_key(&sig) else {
            let message = "disabled: `same` must include name or value".to_string();
            notices.push(Notice { module, message });
            continue;
        };
        for bucket in buckets(&defs, block).values() {
            for (i, a) in bucket.iter().enumerate() {
                let pairs = bucket[i + 1..].iter().filter(|b| matches(&sig, *a, **b, graph));
                findings.extend(pairs.flat_map(|b| {
                    let (a, b) = orient(*a, *b, graph);
                    finding(&sig, a, b, policy)
                }));
            }
        }
    }
    (findings, notices)
}

/// Definitions grouped by their value on the blocking axis; only defs in one group are compared.
fn buckets<'a>(defs: &[DefRef<'a>], block: &str) -> BTreeMap<String, Vec<DefRef<'a>>> {
    let mut buckets: BTreeMap<String, Vec<DefRef>> = BTreeMap::new();
    for d in defs {
        if let Some(k) = key_of(*d, block) {
            buckets.entry(k).or_default().push(*d);
        }
    }
    buckets
}
