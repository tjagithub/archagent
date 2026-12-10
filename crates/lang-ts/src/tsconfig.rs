//! `tsconfig.json` and `jsconfig.json`: `extends`, `baseUrl` and `paths`. They are JSON with comments.

use archagent_core::facts::{FileFacts, TsConfig};
use serde_json::Value;

pub fn is_tsconfig(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == "jsconfig.json" || name.starts_with("tsconfig.") && name.ends_with(".json")
}

/// Where a comment that starts at `i` ends, if one does.
fn comment_end(b: &[u8], i: usize) -> Option<usize> {
    if b[i..].starts_with(b"//") {
        return Some(b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |p| i + p));
    }
    if b[i..].starts_with(b"/*") {
        return Some(b[i + 2..].windows(2).position(|w| w == b"*/").map_or(b.len(), |p| i + p + 4));
    }
    None
}

/// The index after the string that opens at `i`.
fn string_end(b: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return j + 1,
            _ => j += 1,
        }
    }
    b.len()
}

fn drop_trailing_comma(out: &mut Vec<u8>) {
    if let Some(last) = out.iter().rposition(|c| !c.is_ascii_whitespace())
        && out[last] == b','
    {
        out.remove(last);
    }
}

/// JSON with comments to JSON: drops comments and trailing commas, leaving strings alone.
pub fn strip(src: &str) -> String {
    let b = src.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if let Some(end) = comment_end(b, i) {
            i = end;
            continue;
        }
        let end = if b[i] == b'"' { string_end(b, i).min(b.len()) } else { i + 1 };
        if matches!(b[i], b'}' | b']') {
            drop_trailing_comma(&mut out);
        }
        out.extend_from_slice(&b[i..end]);
        i = end;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(items) => items.iter().filter_map(|i| i.as_str().map(str::to_string)).collect(),
        _ => vec![],
    }
}

pub fn analyze(src: &str) -> FileFacts {
    let cfg: Value = match serde_json::from_str(&strip(src)) {
        Ok(cfg) => cfg,
        Err(e) => {
            return FileFacts { parse_errors: vec![format!("tsconfig does not parse: {e}")], ..FileFacts::default() };
        }
    };
    let opts = cfg.get("compilerOptions");
    let paths = opts.and_then(|o| o.get("paths")).and_then(Value::as_object);
    let tsconfig = TsConfig {
        extends: cfg.get("extends").map_or(vec![], strings),
        base_url: opts.and_then(|o| o.get("baseUrl")).and_then(Value::as_str).map(str::to_string),
        paths: paths.map(|m| m.iter().map(|(k, v)| (k.clone(), strings(v))).collect()),
    };
    FileFacts { tsconfig: Some(tsconfig), ..FileFacts::default() }
}
