//! Pages of a Jekyll or Hugo site: the files and dates that the generator needs, or it skips the page.

use archagent_core::dialect::{Dialect, Site};
use archagent_core::doc::Doc;
use serde_json::Value;

use super::problem::{Problem, at};

pub(super) const MODULE: &str = "markdown:site";

fn generator(path: &str, site: &Site) -> Option<Dialect> {
    let nearest =
        site.generators.iter().filter(|(dir, _)| path.starts_with(dir.as_str())).max_by_key(|(dir, _)| dir.len());
    nearest.map(|(_, d)| *d).filter(|d| matches!(d, Dialect::Jekyll | Dialect::Hugo))
}

pub(super) fn is_kind(path: &str, site: &Site) -> bool {
    path.ends_with(".md") && generator(path, site).is_some()
}

fn is_post(path: &str) -> bool {
    path.starts_with("_posts/") || path.contains("/_posts/")
}

/// `YYYY-MM-DD` at the start.
fn dated(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() >= 10
        && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

pub(super) fn problems(path: &str, doc: &Doc, site: &Site) -> Vec<Problem> {
    let mut out = Vec::new();
    if generator(path, site) == Some(Dialect::Jekyll) && is_post(path) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.strip_suffix(".md").or_else(|| name.strip_suffix(".markdown")).unwrap_or(name);
        if !(dated(stem) && stem.as_bytes().get(10) == Some(&b'-') && stem.len() > 11) {
            let message =
                "a post's file name does not start with `YYYY-MM-DD-`, so Jekyll does not build it".to_string();
            out.push(at("misnamed-posts", "post-name", 1, message, "Rename it `YYYY-MM-DD-title.md`."));
        }
        if doc.frontmatter.is_none() {
            let message = "a post without frontmatter is copied as it is, not built, by Jekyll".to_string();
            let fix = "Start the file with `---` and `---`, with a title between.";
            out.push(at("missing-post-frontmatter", "post-frontmatter", 1, message, fix));
        }
    }
    let date = doc.frontmatter.as_ref().and_then(|f| f.values.as_ref().ok()).and_then(|v| v.get("date"));
    if let Some(date) = date
        && !matches!(date, Value::String(s) if dated(s))
    {
        let message = format!("the `date` {date} is not a date as `YYYY-MM-DD` or an ISO time");
        out.push(at("invalid-page-dates", "date", 1, message, "Write `date: 2026-01-31`."));
    }
    out
}
