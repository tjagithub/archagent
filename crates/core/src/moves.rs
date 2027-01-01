//! Findings follow files that moved and cycles that spread, so neither adds a finding that was there before.

use std::collections::{BTreeMap, BTreeSet};

use crate::Finding;

#[cfg(test)]
mod tests;

/// Old path → new path.
pub type Moves = BTreeMap<String, String>;

/// The key of an import cycle → every file in it.
pub type Groups = BTreeMap<String, BTreeSet<String>>;

type Identity = Option<Vec<String>>;

fn moved<'a>(path: &'a str, moves: &'a Moves) -> &'a str {
    moves.get(path).map_or(path, String::as_str)
}

/// The key's parts in any order: a move can swap the two sides of an overlap.
fn by_key(f: &Finding, moves: &Moves) -> Identity {
    let mut parts: Vec<String> = f.key.split(':').map(|p| moved(p, moves).to_string()).collect();
    parts.sort();
    Some(parts)
}

/// The files of an import cycle, whose key names a directory.
fn by_files(f: &Finding, moves: &Moves) -> Identity {
    if f.symbol.is_some() || f.related.is_empty() {
        return None;
    }
    let files: BTreeSet<&str> =
        f.related.iter().map(|l| moved(&l.path, moves)).chain([moved(&f.path, moves)]).collect();
    Some([f.module.as_str()].into_iter().chain(files).map(String::from).collect())
}

/// Whether the new place judges the finding no harder than the old one did.
fn carries_over(old: &Finding, new: &Finding, moves: &Moves) -> bool {
    if new.level > old.level {
        return false;
    }
    match (&old.metric, &new.metric) {
        (Some(o), Some(n)) => n.budget >= o.budget,
        // Only the message of a layer break names the layers, and a break between other layers is a new one.
        _ if old.related.is_empty() => old.message.split(' ').map(|w| moved(w, moves)).eq(new.message.split(' ')),
        _ => true,
    }
}

/// The unmatched cycle that holds the most files of the old one's loop, two at least: it spread to another directory.
fn spread<'a>(old: &Finding, now: &BTreeMap<&str, &'a Finding>, moves: &Moves, groups: &Groups) -> Option<&'a Finding> {
    let files: BTreeSet<&str> =
        old.related.iter().map(|l| moved(&l.path, moves)).chain([moved(&old.path, moves)]).collect();
    let held = groups.iter().filter_map(|(key, members)| {
        let new = *now.get(key.as_str())?;
        let shared = files.iter().filter(|f| members.contains(**f)).count();
        (shared > 1 && new.module == old.module && carries_over(old, new, moves)).then_some((shared, new))
    });
    held.max_by_key(|(shared, _)| *shared).map(|(_, new)| new)
}

/// Gives each original finding the key it has in `changed`, when it is the same finding there: its file moved, or
/// it is an import cycle that spread. `groups` holds the cycles of `changed`.
pub fn follow(original: &mut [Finding], changed: &[Finding], moves: &Moves, groups: &Groups) {
    let mut now: BTreeMap<&str, &Finding> = changed.iter().map(|f| (f.key.as_str(), f)).collect();
    let mut gone: Vec<&mut Finding> = original.iter_mut().filter(|f| now.remove(f.key.as_str()).is_none()).collect();
    let identities: &[fn(&Finding, &Moves) -> Identity] = if moves.is_empty() { &[] } else { &[by_key, by_files] };
    for identity in identities {
        let fresh = now.values().filter_map(|f| Some((identity(f, &Moves::new())?, *f)));
        let mut fresh: BTreeMap<Vec<String>, &Finding> = fresh.collect();
        gone.retain_mut(|old| {
            let Some(id) = identity(old, moves) else { return true };
            let Some(new) = fresh.get(&id).copied().filter(|new| carries_over(old, new, moves)) else { return true };
            fresh.remove(&id);
            now.remove(new.key.as_str());
            old.key = new.key.clone();
            false
        });
    }
    for old in gone {
        if let Some(new) = spread(old, &now, moves, groups) {
            now.remove(new.key.as_str());
            old.key = new.key.clone();
        }
    }
}
