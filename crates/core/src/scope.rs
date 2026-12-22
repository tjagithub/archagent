//! Which rule file judges a path: the nearest folder's, else the root's. Each stands alone (ADR 19).

pub fn contains(dir: &str, path: &str) -> bool {
    dir.is_empty() || path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
}

/// The deepest of `folders` that holds `path`; empty for the root.
pub fn owner<'a>(folders: &'a [String], path: &str) -> &'a str {
    folders.iter().filter(|d| contains(d, path)).max_by_key(|d| d.len()).map_or("", String::as_str)
}
