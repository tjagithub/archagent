//! Path helpers for TypeScript and JavaScript import specifiers.

use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

const RESOLVE_EXTS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

pub(crate) fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// The `*` capture when `subpath` matches the pattern `key`, or `""` for an exact match.
pub(crate) fn capture<'s>(key: &str, subpath: &'s str) -> Option<&'s str> {
    match key.split_once('*') {
        None => (key == subpath).then_some(""),
        Some((pre, post)) => subpath.strip_prefix(pre)?.strip_suffix(post),
    }
}

/// `path` under `dir`, where `""` is the repository root.
pub(crate) fn join(dir: &str, path: &str) -> String {
    if dir.is_empty() { path.to_string() } else { format!("{dir}/{path}") }
}

pub(crate) fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

pub(crate) fn package_name(spec: &str) -> String {
    let mut segs = spec.split('/');
    match (segs.next(), segs.next()) {
        (Some(scope), Some(name)) if scope.starts_with('@') => format!("{scope}/{name}"),
        (Some(first), _) => first.to_string(),
        _ => spec.to_string(),
    }
}

/// A JSON data file by its path alone, as it has no facts. The `unresolved` rule checks that it exists.
pub(crate) fn data_file(base: &str) -> Option<String> {
    if base.ends_with(".json") { normalize(base) } else { None }
}

/// The file `base` names: itself, its TypeScript twin for a `.js` name, with an extension, or its index.
pub(crate) fn probe(base: &str, files: &BTreeSet<&str>) -> Option<String> {
    let base = normalize(base)?;
    let mut candidates = vec![base.clone()];
    for (js, ts) in
        [(".js", ".ts"), (".js", ".tsx"), (".js", ".jsx"), (".jsx", ".tsx"), (".mjs", ".mts"), (".cjs", ".cts")]
    {
        if let Some(stem) = base.strip_suffix(js) {
            candidates.push(format!("{stem}{ts}"));
        }
    }
    candidates.extend(RESOLVE_EXTS.iter().map(|e| format!("{base}.{e}")));
    candidates.extend(RESOLVE_EXTS.iter().map(|e| join(&base, &format!("index.{e}"))));
    candidates.into_iter().find(|c| files.contains(c.as_str()))
}
