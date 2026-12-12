//! Delivery marks per recipient (`view:v1`, `session:3`) and finding key.

use std::collections::BTreeMap;

use archagent_core::inbox::Marked;
use redb::{ReadableDatabase, ReadableTable};

use crate::{MARKS, Store, StoreError, now};

/// Separates the recipient from the finding key; it sorts before every printable character.
const SEP: char = '\u{1f}';

impl Store {
    pub fn marks(&self, recipient: &str) -> Result<BTreeMap<String, Marked>, StoreError> {
        let (start, end) = (format!("{recipient}{SEP}"), format!("{recipient}\u{20}"));
        self.with(|db| {
            let t = db.begin_read()?.open_table(MARKS)?;
            let mut out = BTreeMap::new();
            for row in t.range(start.as_str()..end.as_str())? {
                let (k, v) = row?;
                let key = k.value()[start.len()..].to_string();
                out.insert(key, serde_json::from_slice(v.value())?);
            }
            Ok(out)
        })
    }

    pub fn mark(&self, recipient: &str, marks: &[(String, Marked)]) -> Result<(), StoreError> {
        let at = now();
        self.with(|db| {
            let tx = db.begin_write()?;
            {
                let mut t = tx.open_table(MARKS)?;
                for (key, m) in marks {
                    let m = Marked { at, ..m.clone() };
                    t.insert(format!("{recipient}{SEP}{key}").as_str(), serde_json::to_vec(&m)?.as_slice())?;
                }
            }
            tx.commit()?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests;
