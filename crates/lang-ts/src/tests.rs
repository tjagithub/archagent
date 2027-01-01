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
fn namespace_and_renamed_imports_bind_no_source_names() {
    let f = analyze(
        "src/y.ts",
        "import * as ns from './n';\nimport d, { x as y, z } from './m';\nexport * as all from './k';\n",
    );
    let names: Vec<_> = f.imports.iter().map(|i| i.names.clone().unwrap_or_default().join(",")).collect();
    assert_eq!(names, ["", "d,z", ""]);
}

#[test]
fn imports_in_expressions_and_types_are_read_without_their_query() {
    let src = r#"import W from "./w.ts?worker&url";
const lazy = () => import("./lazy");
import data from "./d.json" with { type: "json" };
type T = import("./t").T<typeof import("./u")>;
async function f(name: string) {
  await import(`./plain`);
  await import(`./${name}`);
  return import("./e.json", { with: { type: "json" } });
}
import legacy = require("./legacy");
"#;
    let f = analyze("src/x.ts", src);
    assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
    let imports: Vec<(&str, u32)> = f.imports.iter().map(|i| (i.specifier.as_str(), i.line)).collect();
    let expected = [("./w.ts", 1), ("./lazy", 2), ("./d.json", 3), ("./t", 4), ("./u", 4), ("./plain", 6)];
    assert_eq!(imports[..6], expected);
    assert_eq!(imports[6..], [("./e.json", 8), ("./legacy", 10)]);
    assert_eq!(f.imports[1].names, Some(vec![]), "a dynamic import binds no names");
}

#[test]
fn collects_imports_and_definitions() {
    let f = analyze("src/x.ts", SRC);
    assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
    let imports: Vec<(&str, u32)> = f.imports.iter().map(|i| (i.specifier.as_str(), i.line)).collect();
    assert_eq!(imports, vec![("./a", 1), ("../b", 2), ("@scope/c", 3)]);
    let names: Vec<_> = f.imports.iter().map(|i| i.names.clone()).collect();
    assert_eq!(names, [Some(vec!["a".to_string()]), None, Some(vec![])]);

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
fn tells_fixed_values_from_computed_ones() {
    let src = r#"import { IMPORTED } from "./m";
enum Level { High = 1 }
const base = -(60 * 1000) as number;
let moving = 1;
const yes = [base * 2, `${base}ms`, { a: [1, , /x/g], ["k" + 1]: null, ...{ b: Level.High } }, undefined] as const;
const frozen = Object.freeze({ kinds: new Set(["a", "b"]) });
const no1 = load();
const no2 = [1, moving];
const no3 = { run: () => 1 };
const no4 = IMPORTED * 2;
const no5 = new Float32Array(16);
const no6 = `${process.env.HOME}/x`;
const no7 = await 1;
"#;
    let f = analyze("src/x.ts", src);
    assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
    let fixed: Vec<&str> = f.defs.iter().filter(|d| d.fixed).map(|d| d.name.as_str()).collect();
    assert_eq!(fixed, ["base", "moving", "yes", "frozen"]);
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

#[test]
fn tsconfigs_read_extends_base_url_and_paths_through_comments() {
    let src = r#"{
        // the base
        "extends": ["./a.json", "../b"], /* two */
        "compilerOptions": {
            "baseUrl": ".",
            "paths": { "@x/*": ["src/x/*", "//not-a-comment"], },
        },
    }"#;
    let cfg = analyze("pkg/tsconfig.build.json", src).tsconfig.expect("a tsconfig");
    assert_eq!(cfg.extends, ["./a.json", "../b"]);
    assert_eq!(cfg.base_url.as_deref(), Some("."));
    assert_eq!(cfg.paths.unwrap(), [("@x/*".to_string(), vec!["src/x/*".to_string(), "//not-a-comment".to_string()])]);
    assert!(analyze("tsconfig.json", "{}").tsconfig.unwrap().paths.is_none());
    assert_eq!(analyze("tsconfig.json", "{").parse_errors.len(), 1);
    assert!(is_source("tsconfig.json") && is_source("a/jsconfig.json") && !is_source("a/tsconfig"));
    let pkg = analyze("package.json", r##"{"imports": {"#lib/*": {"types": "./l/*.d.ts", "default": "./l/*.js"}}}"##);
    assert_eq!(pkg.subpath_imports[0].1, ["./l/*.d.ts", "./l/*.js"]);
}

#[test]
fn lists_members_only_when_the_list_is_complete() {
    let src = r#"
export interface Plain { b: string; "a": number; run(): void; [k: string]: unknown }
export interface Child extends Plain { c: string }
export interface Computed { [Symbol.iterator](): void; d: string }
export type Literal = { x: 1 };
export type Union = { x: 1 } | { y: 1 };
export class Service { #secret = 1; static made = 0; constructor(private repo: Repo, plain: number) {} get size() { return 1; } }
export class Sub extends Service { extra = 1 }
export enum Color { Red, "Dark-Blue" }
export default class { x = 1 }
"#;
    let f = analyze("src/m.ts", src);
    assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
    let members: Vec<_> = f.defs.iter().map(|d| (d.name.as_str(), d.members.join(","))).collect();
    let expected = [
        ("Plain", "a,b,run"),
        ("Child", ""),
        ("Computed", ""),
        ("Literal", "x"),
        ("Union", ""),
        ("Service", "made,repo,size"),
        ("Sub", ""),
        ("Color", "Dark-Blue,Red"),
        ("default", ""),
    ];
    assert_eq!(members, expected.map(|(name, list)| (name, list.to_string())));
}

#[test]
fn symbols_span_definitions_and_class_members() {
    let f =
        analyze("src/p.ts", "export class Plan {\n  start() {\n    return 1;\n  }\n  #hidden = 1;\n}\nconst x = 1;\n");
    let spans: Vec<(&str, u32, u32)> = f.symbols.iter().map(|s| (s.name.as_str(), s.line, s.end)).collect();
    assert_eq!(spans, [("Plan", 1, 6), ("Plan.start", 2, 4), ("x", 7, 7)]);
}

fn names(f: &FileFacts) -> Vec<(&str, DefKind, bool)> {
    f.defs.iter().map(|d| (d.name.as_str(), d.kind, d.exported)).collect()
}

#[test]
fn a_default_export_keeps_its_own_name_and_members() {
    let f = analyze("src/d.ts", "export default class Plan {\n  start() {}\n}\n");
    assert_eq!(names(&f), [("Plan", DefKind::Class, true)]);
    assert_eq!(f.defs[0].members, ["start"]);
    assert_eq!(f.symbols[1].name, "Plan.start");
    let f = analyze("src/d.ts", "export default function run() {}");
    assert_eq!(names(&f), [("run", DefKind::Function, true)]);
    let f = analyze("src/d.ts", "export default interface Port { send(): void }");
    assert_eq!(names(&f), [("Port", DefKind::Interface, true)]);
    assert_eq!(f.defs[0].members, ["send"]);
    let f = analyze("src/d.ts", "export default 1;");
    assert!(f.defs.is_empty() && f.parse_errors.is_empty(), "a bare value has no name");
}

#[test]
fn statements_that_name_nothing_leave_no_facts() {
    for src in ["const { a, b: [c] } = load();", "declare module 'x' {}", "run();", "export {};", "export = run;"] {
        let f = analyze("src/n.ts", src);
        assert!(f.defs.is_empty() && f.imports.is_empty(), "{src}: {:?} {:?}", f.defs, f.imports);
        assert!(f.parse_errors.is_empty(), "{src}: {:?}", f.parse_errors);
    }
}

#[test]
fn nameless_declarations_are_not_definitions() {
    for src in ["function () {}", "class {}"] {
        let f = analyze("src/n.ts", src);
        assert!(f.defs.is_empty() && f.symbols.is_empty(), "{src}: {:?}", f.defs);
    }
}

/// Half of a surrogate pair is legal in a JS string, but it is no text: no path and no member name.
#[test]
fn half_a_surrogate_pair_names_nothing() {
    let src = r#"import "\u{D800}";
import "./real";
export interface Odd { "\u{D800}": string; plain: string }
"#;
    let f = analyze("src/s.ts", src);
    let imports: Vec<&str> = f.imports.iter().map(|i| i.specifier.as_str()).collect();
    assert_eq!(imports, ["./real"]);
    assert!(f.defs[0].members.is_empty(), "{:?}", f.defs[0].members);
}

#[test]
fn a_destructured_parameter_property_makes_the_member_list_incomplete() {
    let f = analyze("src/c.ts", "class A { constructor(private { x }: P) {} run() {} }");
    assert!(f.defs.is_empty() || f.defs[0].members.is_empty(), "{:?}", f.defs);
}

#[test]
fn an_import_of_a_computed_path_is_skipped() {
    let f = analyze("src/i.ts", "const load = (p: string) => [import(p), import('./known')];");
    let imports: Vec<&str> = f.imports.iter().map(|i| i.specifier.as_str()).collect();
    assert_eq!(imports, ["./known"]);
}

#[test]
fn exports_without_subpaths_are_conditions_of_the_package_itself() {
    let f = analyze("package.json", r#"{"exports": {"types": "./i.d.ts", "default": "./i.js", "node": null}}"#);
    assert_eq!(f.exports, [(".".to_string(), vec!["./i.d.ts".to_string(), "./i.js".to_string()])]);
    let cfg = analyze("tsconfig.json", r#"{"extends": 3}"#).tsconfig.expect("a tsconfig");
    assert!(cfg.extends.is_empty());
    let cfg = analyze("tsconfig.json", r#"{"extends": "./base.json"}"#).tsconfig.expect("a tsconfig");
    assert_eq!(cfg.extends, ["./base.json"]);
}

#[test]
fn a_file_after_a_huge_one_gets_its_own_facts() {
    let huge: String = (0..20_000).map(|i| format!("const c{i} = {i};\n")).collect();
    assert_eq!(analyze("src/huge.ts", &huge).defs.len(), 20_000);
    let kept = ARENA.with_borrow(Allocator::capacity);
    assert!(kept <= KEEP_ARENA, "{kept} bytes kept");
    assert_eq!(names(&analyze("src/a.ts", "const a = 1;")), [("a", DefKind::Const, false)]);
}

#[test]
fn only_exports_from_another_file_are_reexports() {
    let f = analyze(
        "src/y.ts",
        "import { a } from './a';\nexport * from './b';\nexport { c } from './c';\nimport './d';\n",
    );
    let passed: Vec<_> = f.imports.iter().filter(|i| i.reexport).map(|i| i.specifier.as_str()).collect();
    assert_eq!(passed, ["./b", "./c"]);
}

#[test]
fn only_imports_written_as_types_are_type_only() {
    let types = "import type { A } from './a';\nimport { type B } from './b';\nexport type { C } from './c';\n\
        export { type D } from './d';\nexport type * from './e';\nlet f: import('./f').F;\n";
    let values = "import { type G, g } from './g';\nimport './h';\nimport {} from './i';\nimport('./j');\n\
        export * from './k';\nexport { l } from './l';\nimport { m } from './m';\n";
    for (src, type_only) in [(types, true), (values, false)] {
        let f = analyze("src/z.ts", src);
        assert!(f.parse_errors.is_empty(), "{:?}", f.parse_errors);
        assert_eq!(f.imports.len(), src.lines().count());
        f.imports.iter().for_each(|i| assert_eq!(i.type_only, type_only, "{}", i.specifier));
    }
}
