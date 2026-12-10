//! Finds files that moved between two snapshots, scored as git does: the share of text both files hold.

use std::collections::{BTreeMap, HashMap};

use crate::{Repo, Result, Snapshot};

#[cfg(test)]
mod tests;

/// Git's default for `-M`.
const SIMILAR: f64 = 0.5;
/// Past this many pairs only files that keep their name are compared, so a mass move stays cheap.
const MAX_PAIRS: usize = 100_000;

/// The bytes of each distinct line, and of the whole text.
#[derive(Default)]
struct Text {
    lines: HashMap<String, usize>,
    size: usize,
}

impl Text {
    fn new(text: &str) -> Self {
        let mut lines = HashMap::new();
        for line in text.split_inclusive('\n') {
            *lines.entry(line.to_string()).or_default() += line.len();
        }
        Self { lines, size: text.len() }
    }

    fn similarity(&self, other: &Text) -> f64 {
        let (small, large) = (self.size.min(other.size) as f64, self.size.max(other.size).max(1) as f64);
        if small / large < SIMILAR {
            return 0.0;
        }
        let shared = |(line, n): (&String, &usize)| other.lines.get(line).map_or(0, |m| *n.min(m));
        self.lines.iter().map(shared).sum::<usize>() as f64 / large
    }
}

fn name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, n)| n)
}

/// Each old path with its new one, best score first, then files that keep their name. A path is used once.
fn pair<'a>(mut scored: Vec<(f64, &'a str, &'a str)>) -> BTreeMap<&'a str, &'a str> {
    let rank = |&(score, a, b): &(f64, &'a str, &'a str)| (score, name(a) == name(b));
    scored.sort_by(|x, y| rank(y).partial_cmp(&rank(x)).unwrap().then_with(|| (x.1, x.2).cmp(&(y.1, y.2))));
    let (mut out, mut taken) = (BTreeMap::new(), std::collections::BTreeSet::new());
    for (_, a, b) in scored {
        if !out.contains_key(a) && taken.insert(b) {
            out.insert(a, b);
        }
    }
    out
}

impl Repo {
    /// Old path → new path for the files that moved from `before` to `after`, edited or not.
    #[hotpath::measure]
    pub fn moves(&self, before: &Snapshot, after: &Snapshot) -> Result<BTreeMap<String, String>> {
        let only = |a: &'_ Snapshot, b: &Snapshot| -> Vec<(String, String)> {
            let lone = a.files.iter().filter(|(p, _)| !b.files.contains_key(*p));
            lone.map(|(p, f)| (p.clone(), f.blob.clone())).collect()
        };
        let (removed, added) = (only(before, after), only(after, before));
        if removed.is_empty() || added.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut by_blob: HashMap<&str, Vec<&str>> = HashMap::new();
        added.iter().for_each(|(p, blob)| by_blob.entry(blob).or_default().push(p));
        let same = removed.iter().flat_map(|(p, blob)| {
            by_blob.get(blob.as_str()).into_iter().flatten().map(move |to| (1.0, p.as_str(), *to))
        });
        let mut out = pair(same.collect());
        let found: Vec<&str> = out.values().copied().collect();
        let old: Vec<&str> = removed.iter().map(|(p, _)| p.as_str()).filter(|p| !out.contains_key(p)).collect();
        let new: Vec<&str> = added.iter().map(|(p, _)| p.as_str()).filter(|p| !found.contains(p)).collect();
        if !old.is_empty() && !new.is_empty() {
            out.extend(pair(self.similar((before, &old), (after, &new))?));
        }
        Ok(out.into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect())
    }

    fn similar<'a>(
        &self,
        (before, old): (&Snapshot, &[&'a str]),
        (after, new): (&Snapshot, &[&'a str]),
    ) -> Result<Vec<(f64, &'a str, &'a str)>> {
        let (from, to) = (self.texts(before, old)?, self.texts(after, new)?);
        let named = old.len() * new.len() > MAX_PAIRS;
        let mut out = Vec::new();
        for a in old {
            for b in new.iter().filter(|b| !named || name(a) == name(b)) {
                let (Some(x), Some(y)) = (from.get(*a), to.get(*b)) else { continue };
                let score = x.similarity(y);
                if score >= SIMILAR {
                    out.push((score, *a, *b));
                }
            }
        }
        Ok(out)
    }

    fn texts(&self, snap: &Snapshot, paths: &[&str]) -> Result<HashMap<String, Text>> {
        let mut out = HashMap::new();
        self.contents(snap, paths, &mut |path, _, text| drop(out.insert(path.to_string(), Text::new(text))))?;
        Ok(out)
    }
}
