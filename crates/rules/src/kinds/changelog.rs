//! `CHANGELOG.md` as keepachangelog.com 1.1 writes it.

use archagent_core::doc::Doc;

use super::problem::Problem;

pub(super) const MODULE: &str = "markdown:changelog";

const KINDS: [&str; 6] = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"];

pub(super) fn is_kind(path: &str) -> bool {
    path.rsplit('/').next() == Some("CHANGELOG.md")
}

/// `1.2.3`, with a pre-release or build part allowed.
fn is_version(text: &str) -> bool {
    let core = text.split(['-', '+']).next().unwrap_or_default();
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

/// The date of a release heading, `Some(None)` for `Unreleased`, and `None` when it is neither.
fn release(text: &str) -> Option<Option<&str>> {
    let text = text.trim().trim_end_matches("[YANKED]").trim_end();
    let (version, date) = match text.split_once(" - ") {
        Some((v, d)) => (v, Some(d.trim())),
        None => (text, None),
    };
    let version = version.trim().trim_start_matches('[').trim_end_matches(']');
    match date {
        None if version == "Unreleased" => Some(None),
        Some(date) if is_version(version) && is_date(date) => Some(Some(date)),
        _ => None,
    }
}

pub(super) fn problems(_path: &str, doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut last: Option<&str> = None;
    for h in &doc.headings {
        match h.level {
            2 => match release(&h.text) {
                None => {
                    let message =
                        format!("the heading `{}` is neither `[Unreleased]` nor `[x.y.z] - YYYY-MM-DD`", h.text);
                    out.push((
                        format!("release:{}", h.anchor),
                        h.line,
                        Some(h.text.clone()),
                        message,
                        "Write `## [1.2.3] - 2026-01-31`.",
                    ));
                }
                Some(Some(date)) => {
                    if last.is_some_and(|newer| newer < date) {
                        let message = format!("`{}` is dated after the release above it: newest first", h.text);
                        out.push((
                            format!("order:{}", h.anchor),
                            h.line,
                            Some(h.text.clone()),
                            message,
                            "Put the newest release first.",
                        ));
                    }
                    last = Some(date);
                }
                Some(None) => {}
            },
            3 if !KINDS.contains(&h.text.trim()) => {
                let message = format!("`{}` is not a change type of Keep a Changelog", h.text);
                let fix = "Use Added, Changed, Deprecated, Removed, Fixed or Security.";
                out.push((format!("type:{}", h.anchor), h.line, Some(h.text.clone()), message, fix));
            }
            _ => {}
        }
    }
    out
}
