use archagent_core::facts::{Entry, EntryKind};
use proptest::prelude::*;

use super::entries;

fn names(found: &[Entry], kind: EntryKind) -> Vec<&str> {
    found.iter().filter(|e| e.kind == kind).map(|e| e.name.as_str()).collect()
}

#[test]
fn finds_the_three_ways_in() {
    let src = r#"
import def, { parse, type Shape } from "pkg";
import type { Other } from "pkg";
import * as ns from "./ns";
const a = parse("1");
const { b, c } = await ns.load();
const d = JSON.parse("2") as Shape;
const e = JSON.parse("3");
function local() {}
const f = local();
export function g(x, { y }) {}
export const h = async (z) => z;
export class K { run(p) {} private hide(q) {} }
function listed(r) {}
function hidden(s) {}
export { listed };
"#;
    let found = entries("a.ts", src);
    assert_eq!(names(&found, EntryKind::Import), ["def", "parse", "ns"]);
    assert_eq!(names(&found, EntryKind::Result), ["a", "b", "c", "e"]);
    assert_eq!(names(&found, EntryKind::Parameter), ["g(x)", "g(y)", "h(z)", "K.run(p)", "listed(r)"]);
    let e = found.iter().find(|e| e.name == "e").unwrap();
    assert_eq!((e.from.as_deref(), e.callee.as_deref(), e.line), (None, Some("JSON.parse"), 8));
}

proptest! {
    #[test]
    fn positions_count_utf16_units(lead in "[a-zé😀 ]{0,20}") {
        let src = format!("// {lead}\nimport x from \"p\";\n");
        let found = entries("a.ts", &src);
        let expected = src[..src.find("x from").unwrap()].encode_utf16().count() as u32;
        prop_assert_eq!(found[0].position, expected);
    }

    #[test]
    fn any_text_is_read(src in "\\PC{0,80}") {
        entries("a.ts", &src);
    }
}
