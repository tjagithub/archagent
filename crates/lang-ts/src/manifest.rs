//! `package.json`: the package name, where each export subpath leads, and its `#` imports.

use archagent_core::facts::FileFacts;
use serde_json::Value;

pub fn is_manifest(path: &str) -> bool {
    path == "package.json" || path.ends_with("/package.json")
}

/// Every string target under an export value, in the order its conditions are listed.
fn targets(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|i| targets(i, out)),
        Value::Object(conds) => conds.values().for_each(|c| targets(c, out)),
        _ => {}
    }
}

fn all_targets(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    targets(v, &mut out);
    out
}

/// The entries of a subpath map whose keys start with `prefix`.
fn subpaths(map: &serde_json::Map<String, Value>, prefix: char) -> Vec<(String, Vec<String>)> {
    map.iter().filter(|(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.clone(), all_targets(v))).collect()
}

fn exports(pkg: &Value) -> Vec<(String, Vec<String>)> {
    match pkg.get("exports") {
        Some(Value::Object(map)) if map.keys().any(|k| k.starts_with('.')) => subpaths(map, '.'),
        Some(v) => vec![(".".into(), all_targets(v))],
        None => {
            let main = ["source", "module", "main"].iter().filter_map(|f| pkg.get(*f)?.as_str().map(str::to_string));
            vec![(".".into(), main.collect())]
        }
    }
}

pub fn analyze(src: &str) -> FileFacts {
    match serde_json::from_str::<Value>(src) {
        Ok(pkg) => FileFacts {
            package: pkg.get("name").and_then(Value::as_str).map(str::to_string),
            exports: exports(&pkg),
            subpath_imports: pkg.get("imports").and_then(Value::as_object).map_or(vec![], |m| subpaths(m, '#')),
            ..FileFacts::default()
        },
        Err(e) => FileFacts { parse_errors: vec![format!("package.json does not parse: {e}")], ..FileFacts::default() },
    }
}
