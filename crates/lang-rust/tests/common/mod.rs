//! Generators for Rust sources: items as tokens, joined by chosen whitespace.

use proptest::prelude::*;

pub const SPACES: &[&str] = &[" ", "  ", "\t", " \t "];
pub const BREAKS: &[&str] = &["\n", " \n", "\n\n  ", "\r\n"];

fn toks(t: &[&str]) -> Vec<String> {
    t.iter().map(|s| s.to_string()).collect()
}

const MODULE: &str = "x[a-z0-9]{0,4}";
const TYPE: &str = "Sx[a-z0-9]{0,4}";
const TRAIT: &str = "Rx[a-z0-9]{0,4}";

/// A `use` path of one to three modules and an item, with `::` as its own token.
fn path() -> impl Strategy<Value = Vec<String>> {
    (prop::collection::vec(MODULE, 1..4), TYPE).prop_map(|(mods, last)| {
        let mut t: Vec<String> = mods.into_iter().flat_map(|m| [m, "::".into()]).collect();
        t.push(last);
        t
    })
}

/// A trait with methods; a method with a default body when true.
fn tr(name: String, methods: Vec<(bool, String)>) -> Vec<String> {
    let mut t = toks(&["pub", "trait", &name, "{"]);
    for (body, m) in methods {
        t.extend(toks(&["fn", &m, "(", "&", "self", ")"]));
        t.extend(toks(if body { &["{", "let", "_", "=", "1", ";", "}"] } else { &[";"] }));
    }
    t.push("}".into());
    t
}

/// One item as tokens. Rust does not care where whitespace goes between tokens.
pub fn item() -> impl Strategy<Value = Vec<String>> {
    prop_oneof![
        path().prop_map(|p| [toks(&["use"]), p, toks(&[";"])].concat()),
        (MODULE, MODULE, TYPE).prop_map(|(a, b, c)| toks(&["use", &a, "::", "{", &b, ",", &b, "::", &c, "}", ";"])),
        (MODULE, MODULE, MODULE).prop_map(|(f, m, g)| toks(&[
            "pub", "fn", &f, "(", "a", ":", "u32", ")", "->", "u32", "{", "if", "a", ">", "1", "{", &m, "::", &g, "(",
            "a", ")", "}", "else", "{", "0", "}", "}"
        ])),
        TYPE.prop_map(|s| toks(&["struct", &s, "{", "xa", ":", "u8", ",", "xb", ":", "u8", "}"])),
        (TRAIT, prop::collection::vec((any::<bool>(), MODULE), 0..4)).prop_map(|(n, m)| tr(n, m)),
        (TYPE, MODULE).prop_map(|(s, m)| toks(&[
            "impl", &s, "{", "fn", &m, "(", "&", "self", ")", "{", "}", "const", "N", ":", "u8", "=", "1", ";", "}"
        ])),
        "C[A-Z0-9]{0,4}".prop_map(|c| toks(&["pub", "const", &c, ":", "u32", "=", "1", "+", "2", ";"])),
        (MODULE, MODULE).prop_map(|(m, g)| toks(&["mod", &m, "{", "pub", "fn", &g, "(", ")", "{", "}", "}"])),
        TYPE.prop_map(|e| toks(&["enum", &e, "{", "A", ",", "B", "(", "u8", ")", "}"])),
    ]
}

pub fn program() -> impl Strategy<Value = Vec<Vec<String>>> {
    prop::collection::vec(item(), 0..12)
}

/// Tokens joined by whitespace: `pick` chooses from `ws` for each gap in turn.
pub fn render(items: &[Vec<String>], ws: &[&str], pick: &[usize]) -> String {
    let mut out = String::new();
    for (i, tok) in items.iter().flatten().enumerate() {
        if i > 0 {
            out.push_str(ws[pick.get(i % pick.len().max(1)).copied().unwrap_or(0) % ws.len()]);
        }
        out.push_str(tok);
    }
    out
}

/// An edit at a position: delete a run, insert a syntax character, or repeat a run.
pub fn edits() -> impl Strategy<Value = Vec<(usize, u8, usize, char)>> {
    let ch = prop_oneof![prop::sample::select("{}()[];,.:=<>&'\"#!/*\\\nr".chars().collect::<Vec<_>>()), any::<char>()];
    prop::collection::vec((any::<usize>(), 0u8..3, 1usize..8, ch), 1..6)
}

pub fn mutate(src: &str, edits: &[(usize, u8, usize, char)]) -> String {
    let mut c: Vec<char> = src.chars().collect();
    for &(at, op, len, ch) in edits {
        let at = if c.is_empty() { 0 } else { at % (c.len() + 1) };
        let end = (at + len).min(c.len());
        match op {
            0 => _ = c.drain(at..end),
            1 => c.insert(at, ch),
            _ => {
                let run: Vec<char> = c[at..end].to_vec();
                c.splice(at..at, run);
            }
        }
    }
    c.into_iter().collect()
}
