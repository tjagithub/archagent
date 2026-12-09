//! What a view or session was sent (ADR 13): a finding goes out once, and again only when it changes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::finding::Compared;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    Delivered,
    /// Seen; the agent works on it.
    Acked,
    /// Left for later; a closing view hands it to its parent.
    Deferred,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marked {
    pub mark: Mark,
    /// The finding's level and metric when it was sent. None for an ack before delivery, until the next delivery fills it.
    pub fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Unix seconds; the store sets it.
    #[serde(default)]
    pub at: i64,
}

impl Marked {
    pub fn new(mark: Mark, fingerprint: Option<String>, reason: Option<String>) -> Self {
        Marked { mark, fingerprint, reason, at: 0 }
    }
}

/// Who receives findings: a view, else a session.
pub fn recipient(view: Option<&str>, session: Option<&str>) -> Option<String> {
    view.map(|v| format!("view:{v}")).or_else(|| session.map(|s| format!("session:{s}")))
}

/// Level and metric: what makes a sent finding worth sending again.
pub fn fingerprint(c: &Compared) -> String {
    let metric = c.finding.metric.as_ref().map_or(String::new(), |m| m.value.to_string());
    format!("{}:{metric}", c.finding.level.as_str())
}

/// The findings not sent yet, and the keys among them that were sent before in another form.
pub fn pending(compared: &[Compared], marks: &BTreeMap<String, Marked>) -> (Vec<Compared>, Vec<String>) {
    let (mut out, mut changed) = (Vec::new(), Vec::new());
    for c in compared {
        match marks.get(&c.finding.key) {
            None => out.push(c.clone()),
            Some(m) if m.fingerprint.as_ref().is_none_or(|f| *f == fingerprint(c)) => {}
            Some(_) => {
                changed.push(c.finding.key.clone());
                out.push(c.clone());
            }
        }
    }
    (out, changed)
}
