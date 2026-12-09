use super::*;

const SRC: &str = r#"import { a } from "./a";
export * from "../b";
export { c } from "@scope/c";

export const FOOBAR =   1 +
  2;
let counter = 0;
export function handle(x: number) {
  if (x > 1) { for (const y of [1]) { if (y) { return 1; } } }
  return 0;
}
class Order {}
export interface Port {}
type Id = string;
enum Color { Red }
export default function () {}
"#;

#[test]
fn collects_imports_and_definitions() {
    let f = analyze("src/x.ts", SRC);
    assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
    let imports: Vec<(&str, u32)> = f.imports.iter().map(|i| (i.specifier.as_str(), i.line)).collect();
    assert_eq!(imports, vec![("./a", 1), ("../b", 2), ("@scope/c", 3)]);

    let defs: Vec<(&str, DefKind, u32, bool)> =
        f.defs.iter().map(|d| (d.name.as_str(), d.kind, d.line, d.exported)).collect();
    assert_eq!(
        defs,
        vec![
            ("FOOBAR", DefKind::Const, 5, true),
            ("counter", DefKind::Variable, 7, false),
            ("handle", DefKind::Function, 8, true),
            ("Order", DefKind::Class, 12, false),
            ("Port", DefKind::Interface, 13, true),
            ("Id", DefKind::Type, 14, false),
            ("Color", DefKind::Enum, 15, false),
            ("default", DefKind::Function, 16, true),
        ]
    );
    assert_eq!(f.defs[0].value.as_deref(), Some("1 + 2"));
}

#[test]
fn measures_complexity() {
    let f = analyze("src/x.ts", SRC);
    let handle = f.functions.iter().find(|m| m.name == "handle").expect("handle measured");
    assert_eq!(handle.line, 8);
    assert!(handle.cognitive >= 6, "cognitive {}", handle.cognitive);
}

#[test]
fn source_filter() {
    assert!(is_source("a/b.tsx"));
    assert!(!is_source("a/b.d.ts"));
    assert!(!is_source("a/b.rs"));
}

#[test]
fn package_manifests_give_name_and_exports_in_condition_order() {
    let f = analyze(
        "p/package.json",
        r#"{"name": "z", "exports": {"./package.json": "./package.json", "./v4": {"types": "./v4.d.ts", "import": ["./v4.js"]}}}"#,
    );
    assert_eq!(f.package.as_deref(), Some("z"));
    assert_eq!(f.exports[1], ("./v4".to_string(), vec!["./v4.d.ts".to_string(), "./v4.js".to_string()]));
    assert_eq!(
        analyze("package.json", r#"{"exports": "./i.js"}"#).exports,
        [(".".to_string(), vec!["./i.js".to_string()])]
    );
    assert_eq!(analyze("package.json", r#"{"module": "m.js", "main": "c.js"}"#).exports[0].1, ["m.js", "c.js"]);
    assert_eq!(analyze("package.json", "{").parse_errors.len(), 1);
    assert!(is_source("package.json") && is_source("a/package.json") && !is_source("a/package.json5"));
}
