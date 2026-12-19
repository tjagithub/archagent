//! Claims on symbols (ADR 18): `symbol:<path>#<name>` covers the lines of one definition wherever it moves.
//! `Type` also covers `Type.member`, so a claim on a Rust type takes its `impl` blocks too.

use crate::facts::Symbol;

/// The path and name of a `symbol:<path>#<name>` scope. A name has no `#`; a path may.
pub fn scope(scope: &str) -> Option<(&str, &str)> {
    let (path, name) = scope.strip_prefix("symbol:")?.rsplit_once('#')?;
    (!path.is_empty() && !name.is_empty()).then_some((path, name))
}

/// `symbol:<path>#<name>`.
pub fn claim(path: &str, name: &str) -> String {
    format!("symbol:{path}#{name}")
}

/// `name` is `of` or one of its members.
pub fn within(name: &str, of: &str) -> bool {
    name.strip_prefix(of).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The line spans that `name` covers.
pub fn spans(symbols: &[Symbol], name: &str) -> Vec<(u32, u32)> {
    symbols.iter().filter(|s| within(&s.name, name)).map(|s| (s.line, s.end)).collect()
}

/// Lines `first..=last` of the old text are replaced; `last == first - 1` inserts before line `first`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub first: u32,
    pub last: u32,
}

/// The one region that differs, after the lines both texts share at the start and the end. None when equal.
pub fn change(old: &str, new: &str) -> Option<Change> {
    if old == new {
        return None;
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    Some(Change { first: head as u32 + 1, last: (a.len() - tail) as u32 })
}

impl Change {
    /// The change falls inside lines `line..=end`. An insertion at either edge is beside it, not in it.
    pub fn hits(&self, (line, end): (u32, u32)) -> bool {
        if self.last < self.first {
            return line < self.first && self.first <= end;
        }
        self.first <= end && self.last >= line
    }
}

/// The innermost symbols the change falls in: a member, not its type as well.
pub fn touched(symbols: &[Symbol], change: Change) -> Vec<String> {
    let hit: Vec<&str> = symbols.iter().filter(|s| change.hits((s.line, s.end))).map(|s| s.name.as_str()).collect();
    let inner = |n: &str| !hit.iter().any(|h| h.strip_prefix(n).is_some_and(|rest| rest.starts_with('.')));
    let mut out: Vec<String> = hit.iter().filter(|n| inner(n)).map(|n| n.to_string()).collect();
    out.sort();
    out.dedup();
    out
}

/// Names in `new` that `old` lacks.
pub fn created(old: &[Symbol], new: &[Symbol]) -> Vec<String> {
    let mut out: Vec<String> =
        new.iter().filter(|n| !old.iter().any(|o| o.name == n.name)).map(|n| n.name.clone()).collect();
    out.sort();
    out.dedup();
    out
}

/// What an edit should claim: the innermost symbols it changes and the outermost it creates.
/// Text inserted into a type to add a member claims the member, not the type.
pub fn to_claim(old: &[Symbol], new: &[Symbol], change: Change) -> Vec<String> {
    let mut made = created(old, new);
    let all = made.clone();
    made.retain(|m| !all.iter().any(|o| o != m && within(m, o)));
    let insertion = change.last < change.first;
    let mut out = touched(old, change);
    out.retain(|t| !(insertion && made.iter().any(|m| within(m, t))));
    out.extend(made);
    out.sort();
    out.dedup();
    out
}

/// `line` names the symbol: the name as a word, or for `Type.member` the member after `.` or `::`.
/// A class is named where its constructor runs.
pub fn named(line: &str, name: &str) -> bool {
    let (member, word) = match name.rsplit_once('.') {
        Some((class, "constructor")) => (false, class),
        Some((_, member)) => (true, member),
        None => (false, name),
    };
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    line.match_indices(word).any(|(at, _)| {
        let (head, tail) = (&line[..at], &line[at + word.len()..]);
        let whole = !head.ends_with(part) && !tail.starts_with(part);
        whole && (!member || head.ends_with('.') || head.ends_with("::"))
    })
}

/// Two claims on the same file overlap when their spans share a line.
pub fn overlap(symbols: &[Symbol], a: &str, b: &str) -> bool {
    let (a, b) = (spans(symbols, a), spans(symbols, b));
    a.iter().any(|x| b.iter().any(|y| x.0 <= y.1 && y.0 <= x.1))
}

#[cfg(test)]
mod tests;
