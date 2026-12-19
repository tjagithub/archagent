//! Claims on lines (ADR 18): `lines:<path>:<first>-<last>` counts in the committed file the claim was made on.
//! `last == first - 1` is the place before line `first`, which a claim on inserted text takes.

use crate::symbols::Change;

/// Lines `old` of one text became lines `new` of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub old: Change,
    pub new: Change,
}

/// The path and lines of a `lines:` scope. A path may hold `:`.
pub fn scope(scope: &str) -> Option<(&str, Change)> {
    let (path, range) = scope.strip_prefix("lines:")?.rsplit_once(':')?;
    let (first, last) = range.split_once('-')?;
    let (first, last): (u32, u32) = (first.parse().ok()?, last.parse().ok()?);
    let ordered = first >= 1 && last >= first - 1;
    (!path.is_empty() && ordered).then_some((path, Change { first, last }))
}

/// `lines:<path>:<first>-<last>`.
pub fn claim(path: &str, Change { first, last }: Change) -> String {
    format!("lines:{path}:{first}-{last}")
}

/// Half-open.
fn open(c: Change) -> (u32, u32) {
    (c.first, c.last + 1)
}

/// Where `span` of the old text is in the new one. A move that cuts into it is taken whole; text inserted beside it
/// stays outside, but for an empty span, which takes what was inserted at its place.
pub fn forward(span: Change, moves: &[Move]) -> Change {
    let (a, b) = open(span);
    let place = |x: u32, past: &dyn Fn(u32, u32) -> bool| {
        let before = moves.iter().map(|m| (open(m.old), open(m.new))).take_while(|((p, q), _)| past(*p, *q)).last();
        before.map_or(x, |((_, q), (_, t))| t + x - q)
    };
    let cut = |x: u32, start: bool| {
        moves.iter().map(|m| (open(m.old), open(m.new))).find(
            |((p, q), _)| {
                if start { *p <= x && x < *q } else { *p < x && x < *q }
            },
        )
    };
    let (first, end) = if a == b {
        let at = moves.iter().map(|m| (open(m.old), open(m.new)));
        match at.clone().find(|((p, q), _)| (*p == a && *q == a) || (*p < a && a < *q)) {
            Some((_, new)) => new,
            None => {
                let x = place(a, &|_, q| q <= a);
                (x, x)
            }
        }
    } else {
        let first = cut(a, true).map_or_else(|| place(a, &|_, q| q <= a), |(_, (r, _))| r);
        let end = cut(b, false).map_or_else(|| place(b, &|p, q| q <= b && p < b), |(_, (_, t))| t);
        (first, end)
    };
    Change { first, last: end.max(first) - 1 }
}

/// Where `span` of the new text was in the old one.
pub fn back(span: Change, moves: &[Move]) -> Change {
    let swapped: Vec<Move> = moves.iter().map(|m| Move { old: m.new, new: m.old }).collect();
    forward(span, &swapped)
}

fn empty(c: Change) -> bool {
    c.last < c.first
}

/// An edit that replaces `change` meets a claim on `span`.
pub fn hits(change: Change, span: Change) -> bool {
    if empty(span) { change == span } else { change.hits((span.first, span.last)) }
}

/// Every line of `change` is in `span`; text inserted at its edge is not.
pub fn holds(span: Change, change: Change) -> bool {
    if empty(change) { hits(change, span) } else { span.first <= change.first && change.last <= span.last }
}

/// Two spans of one text share a line, or a place.
pub fn overlap(a: Change, b: Change) -> bool {
    match (empty(a), empty(b)) {
        (true, _) => hits(a, b),
        (_, true) => hits(b, a),
        _ => a.first <= b.last && b.first <= a.last,
    }
}

#[cfg(test)]
mod tests;
