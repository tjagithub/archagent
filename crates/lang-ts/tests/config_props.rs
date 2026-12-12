//! Round trips of `tsconfig.json` and `package.json` through the adapter.

use archagent_lang_ts::analyze;
use proptest::prelude::*;
use serde_json::{Map, Value, json};

/// Strings that look like comments, quotes and escapes, so the comment stripper must leave them alone.
fn text() -> impl Strategy<Value = String> {
    prop_oneof![r#"[a-z/*\\"\. @~#-]{0,10}"#, "\\PC{0,6}"]
}

fn paths() -> impl Strategy<Value = Vec<(String, Vec<String>)>> {
    prop::collection::btree_map(text(), prop::collection::vec(text(), 0..3), 0..4).prop_map(|m| m.into_iter().collect())
}

/// Pretty JSON with a comment on every line and a trailing comma before every closing bracket.
fn with_comments(v: &Value) -> String {
    let mut lines: Vec<String> = serde_json::to_string_pretty(v).unwrap().lines().map(str::to_string).collect();
    for i in 1..lines.len() {
        let closes = lines[i].trim_start().starts_with(['}', ']']);
        if closes && !lines[i - 1].ends_with(['{', '[']) {
            lines[i - 1].push(',');
        }
    }
    let lines = lines.iter().map(|l| format!("/* a */ {l} // b \"c\" /*"));
    format!("// header\n{}\n", lines.collect::<Vec<_>>().join("\n"))
}

/// Every string under an export value, depth first in the order written.
fn flatten(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|i| flatten(i, out)),
        Value::Object(o) => o.values().for_each(|i| flatten(i, out)),
        _ => {}
    }
}

fn target() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof!["\\./[a-z]{1,5}\\.js".prop_map(Value::from), Just(Value::Null)];
    leaf.prop_recursive(2, 12, 3, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..3).prop_map(Value::Array),
            prop::collection::vec(("[a-z]{1,6}", inner), 0..3)
                .prop_map(|kv| Value::Object(kv.into_iter().collect::<Map<_, _>>())),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tsconfig_settings_survive_comments_and_trailing_commas(
        extends in prop::collection::vec(text(), 0..3),
        base in prop::option::of(text()),
        paths in paths(),
    ) {
        let mut opts = Map::new();
        if let Some(b) = &base {
            opts.insert("baseUrl".into(), b.clone().into());
        }
        let map: Map<String, Value> = paths.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        opts.insert("paths".into(), Value::Object(map));
        let src = with_comments(&json!({ "extends": extends, "compilerOptions": opts }));
        let f = analyze("pkg/tsconfig.json", &src);
        prop_assert!(f.parse_errors.is_empty(), "{:?}\n{src}", f.parse_errors);
        let cfg = f.tsconfig.unwrap();
        prop_assert_eq!(cfg.extends, extends);
        prop_assert_eq!(cfg.base_url, base);
        prop_assert_eq!(cfg.paths, Some(paths));
    }

    #[test]
    fn manifest_exports_keep_every_target_in_condition_order(
        name in "[a-z@/-]{1,12}",
        exports in prop::collection::btree_map("\\./[a-z*]{0,5}", target(), 1..4),
    ) {
        let map: Map<String, Value> = exports.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let f = analyze("p/package.json", &json!({ "name": name, "exports": map }).to_string());
        prop_assert_eq!(f.package, Some(name));
        let want: Vec<(String, Vec<String>)> = exports
            .iter()
            .map(|(k, v)| {
                let mut out = vec![];
                flatten(v, &mut out);
                (k.clone(), out)
            })
            .collect();
        prop_assert_eq!(f.exports, want);
    }
}
