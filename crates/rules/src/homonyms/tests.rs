use archagent_core::facts::FileFacts;
use archagent_core::{Config, Policy};

use crate::{Analysis, evaluate};

fn facts(path: &str, src: &str) -> FileFacts {
    if archagent_lang_rust::is_source(path) {
        archagent_lang_rust::analyze(path, src)
    } else {
        archagent_lang_ts::analyze(path, src)
    }
}

/// (key, message) of each homonym finding.
fn homonyms(toml: &str, files: &[(&str, &str)]) -> Vec<(String, String)> {
    let files = files.iter().map(|(p, s)| (p.to_string(), facts(p, s).into())).collect();
    let policy = Policy::new(Config::parse(toml, "test").unwrap()).unwrap();
    let eval = evaluate(&Analysis { files, ..Analysis::default() }, &policy).unwrap();
    eval.findings
        .into_iter()
        .filter(|f| f.module == "signature:homonym")
        .map(|f| (f.key.trim_start_matches("signature:homonym:").to_string(), f.message))
        .collect()
}

const SALES: &str = "export interface Order { id: string; lines: string[]; total: number }\n";
const SHIPPING: &str = "export class Order { id = ''; address = ''; carrier = ''; ship() {} }\n";

#[test]
fn one_name_with_two_meanings_in_one_context() {
    let found = homonyms("", &[("src/sales/order.ts", SALES), ("src/shipping/order.ts", SHIPPING)]);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].0, "src/shipping/order.ts:Order:src/sales/order.ts:Order");
    assert!(found[0].1.ends_with("members (lines, total → address, carrier, ship)."), "{}", found[0].1);
}

#[test]
fn bounded_contexts_and_packages_keep_their_own_meaning() {
    let files = [("src/sales/order.ts", SALES), ("src/shipping/order.ts", SHIPPING)];
    let sales = "[[context]]\nname = \"sales\"\npaths = [\"src/sales/**\"]\n";
    assert!(homonyms(sales, &files).is_empty());
    let nested = "[[context]]\nname = \"all\"\npaths = [\"src/**\"]\n";
    assert_eq!(homonyms(nested, &files).len(), 1);
    assert!(homonyms(&format!("{nested}{sales}"), &files).is_empty());

    let packages = [
        ("package.json", "{}"),
        ("packages/a/package.json", r#"{"name": "a"}"#),
        ("packages/a/src/order.ts", SALES),
        ("packages/b/package.json", r#"{"name": "b"}"#),
        ("packages/b/src/order.ts", SHIPPING),
    ];
    assert!(homonyms("", &packages).is_empty());
    let shared = "[[context]]\nname = \"shop\"\npaths = [\"packages/**\"]\n";
    assert_eq!(homonyms(shared, &packages).len(), 1);
}

#[test]
fn similar_private_merged_or_unknown_shapes_are_not_homonyms() {
    let quiet = |other: &str| {
        let found = homonyms("", &[("src/a.ts", SALES), ("src/b.ts", other)]);
        assert!(found.is_empty(), "{other}: {found:#?}");
    };
    quiet("export type Order = { id: string; lines: string[]; total: number; note: string };\n");
    quiet("interface Order { address: string }\n");
    quiet("export interface Order extends Base { address: string }\n");
    quiet("export type Order = Base & { address: string };\n");
    quiet("export interface order { address: string }\n");
    let merged = format!("{SALES}export interface Order {{ address: string; carrier: string }}\n");
    assert!(homonyms("", &[("src/a.ts", &merged)]).is_empty());
}

#[test]
fn rust_homonyms_stay_inside_a_crate() {
    let files = [
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n"),
        ("crates/a/src/lib.rs", "pub mod x;\npub struct Claim { scope: String, session: u32 }\n"),
        ("crates/a/src/x.rs", "pub enum Claim { Open, Closed }\n"),
        ("crates/b/Cargo.toml", "[package]\nname = \"b\"\n"),
        ("crates/b/src/lib.rs", "pub trait Claim { fn pay(&self); }\n"),
    ];
    let keys: Vec<_> = homonyms("", &files).into_iter().map(|(key, _)| key).collect();
    assert_eq!(keys, ["crates/a/src/x.rs:Claim:crates/a/src/lib.rs:Claim"]);
}
