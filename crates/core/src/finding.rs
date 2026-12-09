use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::level::Level;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub path: String,
    pub line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A measured value where higher is worse, with the budget it is judged against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub name: String,
    pub value: f64,
    pub budget: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// Module that produced it, for example `complexity` or `signature:conflicting-truth`.
    pub module: String,
    /// Stable identity across snapshots. It never contains a line number.
    pub key: String,
    pub path: String,
    pub line: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<Metric>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Location>,
    pub level: Level,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    New,
    Worsened,
    Unchanged,
    Improved,
    Resolved,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Worsened => "worsened",
            Status::Unchanged => "unchanged",
            Status::Improved => "improved",
            Status::Resolved => "resolved",
        }
    }
}

/// One finding compared between the original and the changed snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Compared {
    pub status: Status,
    /// The changed finding, or the original one when resolved.
    pub finding: Finding,
    /// The original metric value, when the finding existed before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<f64>,
    /// Where each acceptance of a new or worse finding came from. An accepted finding does not fail.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted: Vec<String>,
}

impl Compared {
    pub fn is_regression(&self) -> bool {
        matches!(self.status, Status::New | Status::Worsened)
    }

    /// New or worse at enforce level, and not accepted: this fails a check.
    pub fn fails(&self) -> bool {
        self.finding.level == Level::Enforce && self.is_regression() && self.accepted.is_empty()
    }
}

pub fn compare(original: &[Finding], changed: &[Finding]) -> Vec<Compared> {
    let before: BTreeMap<&str, &Finding> = original.iter().map(|f| (f.key.as_str(), f)).collect();
    let after: BTreeMap<&str, &Finding> = changed.iter().map(|f| (f.key.as_str(), f)).collect();
    let mut out = Vec::new();
    for (key, f) in &after {
        let old = before.get(key);
        let before_value = old.and_then(|o| o.metric.as_ref()).map(|m| m.value);
        let status = match (old, before_value, f.metric.as_ref()) {
            (None, _, _) => Status::New,
            (Some(_), Some(b), Some(m)) if m.value > b => Status::Worsened,
            (Some(_), Some(b), Some(m)) if m.value < b => Status::Improved,
            _ => Status::Unchanged,
        };
        out.push(Compared { status, finding: (*f).clone(), before: before_value, accepted: vec![] });
    }
    for (key, f) in &before {
        if !after.contains_key(key) {
            let before_value = f.metric.as_ref().map(|m| m.value);
            let finding = (*f).clone();
            out.push(Compared { status: Status::Resolved, finding, before: before_value, accepted: vec![] });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(key: &str, value: Option<f64>) -> Finding {
        Finding {
            module: "m".into(),
            key: key.into(),
            path: "a.ts".into(),
            line: 1,
            symbol: None,
            message: String::new(),
            fix: None,
            metric: value.map(|value| Metric { name: "x".into(), value, budget: 10.0 }),
            related: vec![],
            level: Level::Enforce,
            views: vec![],
        }
    }

    #[test]
    fn statuses() {
        let original = [f("same", Some(12.0)), f("worse", Some(11.0)), f("better", Some(20.0)), f("gone", None)];
        let changed = [f("same", Some(12.0)), f("worse", Some(14.0)), f("better", Some(12.0)), f("fresh", None)];
        let got: BTreeMap<String, (Status, Option<f64>)> =
            compare(&original, &changed).into_iter().map(|c| (c.finding.key.clone(), (c.status, c.before))).collect();
        assert_eq!(got["same"], (Status::Unchanged, Some(12.0)));
        assert_eq!(got["worse"], (Status::Worsened, Some(11.0)));
        assert_eq!(got["better"], (Status::Improved, Some(20.0)));
        assert_eq!(got["gone"].0, Status::Resolved);
        assert_eq!(got["fresh"], (Status::New, None));
    }
}
