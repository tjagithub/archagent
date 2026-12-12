//! Generators for TypeScript sources: statements as tokens, joined by chosen whitespace.

use proptest::prelude::*;

pub const SPACES: &[&str] = &[" ", "  ", "\t", " \t "];
pub const BREAKS: &[&str] = &["\n", " \n", "\n\n  ", "\r\n"];

fn toks(t: &[&str]) -> Vec<String> {
    t.iter().map(|s| s.to_string()).collect()
}

fn quoted(s: String) -> String {
    format!("\"{s}\"")
}

fn spec() -> impl Strategy<Value = String> {
    prop_oneof!["\\./[a-z]{1,6}", "\\.\\./[a-z]{1,4}/[a-z]{1,4}", "@[a-z]{1,4}/[a-z]{1,4}", "[a-z]{1,6}"]
        .prop_map(quoted)
}

const VALUE: &str = "x[a-z0-9]{0,5}";
const TYPE: &str = "Tx[a-z0-9]{0,4}";

/// A class member: a method when true, else a field.
fn class(exported: bool, name: String, members: Vec<(bool, String)>) -> Vec<String> {
    let mut t = if exported { toks(&["export", "class", &name, "{"]) } else { toks(&["class", &name, "{"]) };
    for (method, m) in members {
        let body: &[&str] = if method { &["(", ")", "{", "return", "1", ";", "}"] } else { &["=", "1", ";"] };
        t.push(m);
        t.extend(toks(body));
    }
    t.push("}".into());
    t
}

/// One statement as tokens. No token pair may need to stay on one line, so any whitespace fits between them.
pub fn statement() -> impl Strategy<Value = Vec<String>> {
    prop_oneof![
        (VALUE, spec()).prop_map(|(n, s)| toks(&["import", "{", &n, "}", "from", &s, ";"])),
        (VALUE, spec()).prop_map(|(n, s)| toks(&["import", "*", "as", &n, "from", &s, ";"])),
        (VALUE, VALUE, spec()).prop_map(|(n, m, s)| toks(&["import", &n, ",", "{", &m, "}", "from", &s, ";"])),
        spec().prop_map(|s| toks(&["export", "*", "from", &s, ";"])),
        (VALUE, spec()).prop_map(|(n, s)| toks(&["export", "{", &n, "}", "from", &s, ";"])),
        (VALUE, spec()).prop_map(|(n, s)| toks(&["const", &n, "=", "(", ")=>", "import", "(", &s, ")", ";"])),
        (any::<bool>(), VALUE).prop_map(|(e, n)| {
            let t = toks(&["const", &n, "=", "1", "+", "[", "2", ",", "3", "]", ";"]);
            if e { [vec!["export".into()], t].concat() } else { t }
        }),
        VALUE.prop_map(|n| toks(&["let", &n, "=", "0", ";"])),
        VALUE.prop_map(|n| toks(&[
            "function", &n, "(", "a", ")", "{", "if", "(", "a", ")", "{", "a", "=", "1", ";", "}", "}"
        ])),
        (any::<bool>(), TYPE, prop::collection::vec((any::<bool>(), VALUE), 0..4)).prop_map(|(e, n, m)| class(e, n, m)),
        (TYPE, VALUE).prop_map(|(n, m)| toks(&["export", "interface", &n, "{", &m, ":", "string", ";", "}"])),
        TYPE.prop_map(|n| toks(&["enum", &n, "{", "A", ",", "B", "}"])),
    ]
}

pub fn program() -> impl Strategy<Value = Vec<Vec<String>>> {
    prop::collection::vec(statement(), 0..12)
}

/// Tokens joined by whitespace: `pick` chooses from `ws` for each gap in turn.
pub fn render(stmts: &[Vec<String>], ws: &[&str], pick: &[usize]) -> String {
    let mut out = String::new();
    for (i, tok) in stmts.iter().flatten().enumerate() {
        if i > 0 {
            out.push_str(ws[pick.get(i % pick.len().max(1)).copied().unwrap_or(0) % ws.len()]);
        }
        out.push_str(tok);
    }
    out
}

/// An edit at a position: delete a run, insert a syntax character, or repeat a run.
pub fn edits() -> impl Strategy<Value = Vec<(usize, u8, usize, char)>> {
    let ch =
        prop_oneof![prop::sample::select("{}()[];,.=<>\"'`/*\\\n@#!?:".chars().collect::<Vec<_>>()), any::<char>()];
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
