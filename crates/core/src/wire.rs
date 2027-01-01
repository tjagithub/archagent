//! The wire form of a delivered group. Each item is its compared finding flattened, without what the group
//! already says (module, status, and name, level and fix when they match) or `before` when it equals the metric.

use serde::de::Error as _;
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::delivery::Group;
use crate::finding::{Compared, Status};
use crate::level::Level;

/// Fields of `Compared` itself; every other item key belongs to its `Finding`.
const OUTER: [&str; 3] = ["status", "before", "accepted"];

#[derive(Serialize, Deserialize)]
struct Wire {
    module: String,
    level: Level,
    status: Status,
    /// The fix every finding of the group shares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fix: Option<String>,
    findings: Vec<Map<String, Value>>,
}

fn metric_value(item: &Map<String, Value>) -> Option<Value> {
    item.get("metric")?.get("value").cloned()
}

fn shared_fix(g: &Group) -> Option<String> {
    let first = g.findings.first()?.finding.fix.clone()?;
    g.findings.iter().all(|c| c.finding.fix.as_ref() == Some(&first)).then_some(first)
}

impl Serialize for Group {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let fix = shared_fix(self);
        let level = serde_json::to_value(self.level).map_err(S::Error::custom)?;
        let status = serde_json::to_value(self.status).map_err(S::Error::custom)?;
        let module = Value::String(self.module.clone());
        let mut findings = Vec::with_capacity(self.findings.len());
        for c in &self.findings {
            let Value::Object(mut item) = serde_json::to_value(c).map_err(S::Error::custom)? else {
                return Err(S::Error::custom("a compared finding is not an object"));
            };
            if let Some(Value::Object(f)) = item.remove("finding") {
                item.extend(f);
            }
            item.remove("module");
            for (k, v) in [("name", &module), ("level", &level), ("status", &status)] {
                if item.get(k) == Some(v) {
                    item.remove(k);
                }
            }
            match (item.get("before"), metric_value(&item)) {
                (Some(b), Some(m)) if *b == m => drop(item.remove("before")),
                (None, Some(_)) => drop(item.insert("before".into(), Value::Null)),
                _ => {}
            }
            if fix.is_some() {
                item.remove("fix");
            }
            findings.push(item);
        }
        Wire { module: self.module.clone(), level: self.level, status: self.status, fix, findings }.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Group {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let w = Wire::deserialize(d)?;
        let level = serde_json::to_value(w.level).map_err(D::Error::custom)?;
        let status = serde_json::to_value(w.status).map_err(D::Error::custom)?;
        let mut findings = Vec::with_capacity(w.findings.len());
        for mut item in w.findings {
            if let Some(m) = metric_value(&item) {
                item.entry("before").or_insert(m);
            }
            item.entry("status").or_insert_with(|| status.clone());
            let mut outer: Map<String, Value> =
                OUTER.iter().filter_map(|k| item.remove(*k).map(|v| (k.to_string(), v))).collect();
            item.insert("module".into(), Value::String(w.module.clone()));
            item.entry("name").or_insert_with(|| Value::String(w.module.clone()));
            item.entry("level").or_insert_with(|| level.clone());
            if let Some(fix) = &w.fix {
                item.entry("fix").or_insert_with(|| Value::String(fix.clone()));
            }
            outer.insert("finding".into(), Value::Object(item));
            findings.push(serde_json::from_value::<Compared>(Value::Object(outer)).map_err(D::Error::custom)?);
        }
        Ok(Group { module: w.module, level: w.level, status: w.status, findings })
    }
}

#[cfg(test)]
mod tests;
