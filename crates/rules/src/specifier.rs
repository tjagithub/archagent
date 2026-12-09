//! Path helpers for TypeScript and JavaScript import specifiers.

use std::collections::BTreeSet;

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

pub(crate) fn package_name(spec: &str) -> String {
    let mut segs = spec.split('/');
    match (segs.next(), segs.next()) {
        (Some(scope), Some(name)) if scope.starts_with('@') => format!("{scope}/{name}"),
        (Some(first), _) => first.to_string(),
        _ => spec.to_string(),
    }
}

/// The file `base` names: itself, its TypeScript twin for a `.js` name, with an extension, or its index.
pub(crate) fn probe(base: &str, files: &BTreeSet<&str>) -> Option<String> {
    let base = normalize(base)?;
    let mut candidates = vec![base.clone()];
    for (js, ts) in [(".js", ".ts"), (".jsx", ".tsx"), (".mjs", ".mts"), (".cjs", ".cts")] {
        if let Some(stem) = base.strip_suffix(js) {
            candidates.push(format!("{stem}{ts}"));
        }
    }
    candidates.extend(RESOLVE_EXTS.iter().map(|e| format!("{base}.{e}")));
    candidates.extend(RESOLVE_EXTS.iter().map(|e| format!("{base}/index.{e}")));
    candidates.into_iter().find(|c| files.contains(c.as_str()))
}
