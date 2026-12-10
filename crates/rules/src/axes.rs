//! Position axes. Each axis scores how similar two definitions are on one dimension.

use archagent_core::facts::{Def, DefKind};

use crate::graph::Graph;

/// A definition and the file it is in.
#[derive(Debug, Clone, Copy)]
pub struct DefRef<'a> {
    pub path: &'a str,
    pub def: &'a Def,
}

pub trait Axis: Sync {
    fn name(&self) -> &'static str;
    /// 0.0 to 1.0, or `None` when the axis cannot compare the two.
    fn similarity(&self, a: DefRef, b: DefRef, graph: &Graph) -> Option<f32>;
    /// The two feature values, for messages.
    fn describe(&self, a: DefRef, b: DefRef) -> Option<String> {
        let _ = (a, b);
        None
    }
}

pub const THRESHOLD: f32 = 0.5;

pub fn normalize_name(name: &str) -> String {
    name.chars().filter(|c| *c != '_' && *c != '-').flat_map(char::to_lowercase).collect()
}

fn score(same: bool) -> f32 {
    if same { 1.0 } else { 0.0 }
}

struct Name;
impl Axis for Name {
    fn name(&self) -> &'static str {
        "name"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        // Rust spells a type and a function apart by case (`Summary`, `summary`), so its names compare exactly.
        if a.path.ends_with(".rs") || b.path.ends_with(".rs") {
            return Some(score(a.def.name == b.def.name));
        }
        Some(score(normalize_name(&a.def.name) == normalize_name(&b.def.name)))
    }
}

/// Whether one definition is visible where the other is defined.
struct Scope;
impl Axis for Scope {
    fn name(&self) -> &'static str {
        "scope"
    }
    fn similarity(&self, a: DefRef, b: DefRef, graph: &Graph) -> Option<f32> {
        let visible = a.path == b.path
            || (a.def.exported && graph.imports_file(b.path, a.path))
            || (b.def.exported && graph.imports_file(a.path, b.path));
        Some(score(visible))
    }
}

fn kind_family(k: DefKind) -> &'static str {
    match k {
        DefKind::Const | DefKind::Variable => "binding",
        DefKind::Function => "function",
        DefKind::Class | DefKind::Struct => "class",
        DefKind::Interface | DefKind::Trait | DefKind::Type => "type",
        DefKind::Enum => "enum",
    }
}

struct Kind;
impl Axis for Kind {
    fn name(&self) -> &'static str {
        "kind"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        Some(score(kind_family(a.def.kind) == kind_family(b.def.kind)))
    }
    fn describe(&self, a: DefRef, b: DefRef) -> Option<String> {
        Some(format!("{} → {}", kind_family(a.def.kind), kind_family(b.def.kind)))
    }
}

struct Value;
impl Axis for Value {
    fn name(&self) -> &'static str {
        "value"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        Some(score(a.def.value.as_ref()? == b.def.value.as_ref()?))
    }
    fn describe(&self, a: DefRef, b: DefRef) -> Option<String> {
        Some(format!("{} → {}", a.def.value.as_deref()?, b.def.value.as_deref()?))
    }
}

/// Both values are the same on every run, so they can state a fact. A computed one states how to get it.
struct Fixed;
impl Axis for Fixed {
    fn name(&self) -> &'static str {
        "fixed"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        Some(score(a.def.fixed && b.def.fixed))
    }
}

/// One definition is usable by its bare name where the other is: same file, or imported by name, not through a
/// namespace (`import * as ns`).
struct VisibleName;
impl Axis for VisibleName {
    fn name(&self) -> &'static str {
        "visible-name"
    }
    fn similarity(&self, a: DefRef, b: DefRef, graph: &Graph) -> Option<f32> {
        let sees = |x: DefRef, y: DefRef| y.def.exported && graph.imports_name(x.path, y.path, &y.def.name);
        Some(score(a.path == b.path || sees(a, b) || sees(b, a)))
    }
}

/// The name spelled the same. Case and separators often encode the kind: `ParsedArgs` and `parsedArgs`.
struct ExactName;
impl Axis for ExactName {
    fn name(&self) -> &'static str {
        "exact-name"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        Some(score(a.def.name == b.def.name))
    }
}

/// (type, value): the namespaces a definition lives in. A type and a value may share a name.
fn namespaces(k: DefKind) -> (bool, bool) {
    match k {
        DefKind::Const | DefKind::Variable | DefKind::Function => (false, true),
        DefKind::Interface | DefKind::Trait | DefKind::Type => (true, false),
        DefKind::Class | DefKind::Struct | DefKind::Enum => (true, true),
    }
}

fn namespace_name(k: DefKind) -> &'static str {
    match namespaces(k) {
        (true, true) => "type and value",
        (true, false) => "type",
        _ => "value",
    }
}

struct Namespace;
impl Axis for Namespace {
    fn name(&self) -> &'static str {
        "namespace"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        let ((at, av), (bt, bv)) = (namespaces(a.def.kind), namespaces(b.def.kind));
        Some(score((at && bt) || (av && bv)))
    }
    fn describe(&self, a: DefRef, b: DefRef) -> Option<String> {
        Some(format!("{} → {}", namespace_name(a.def.kind), namespace_name(b.def.kind)))
    }
}

/// Both definitions are offered to other files.
struct Exported;
impl Axis for Exported {
    fn name(&self) -> &'static str {
        "exported"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        Some(score(a.def.exported && b.def.exported))
    }
}

/// The same file. TypeScript merges declarations that share a name in one file.
struct File;
impl Axis for File {
    fn name(&self) -> &'static str {
        "file"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        Some(score(a.path == b.path))
    }
}

struct Context;
impl Axis for Context {
    fn name(&self) -> &'static str {
        "context"
    }
    fn similarity(&self, a: DefRef, b: DefRef, graph: &Graph) -> Option<f32> {
        Some(score(graph.contexts.of(a.path)? == graph.contexts.of(b.path)?))
    }
}

/// Shared share of the field, method and variant names (Jaccard). `None` when either list is unknown.
struct Members;
impl Axis for Members {
    fn name(&self) -> &'static str {
        "members"
    }
    fn similarity(&self, a: DefRef, b: DefRef, _: &Graph) -> Option<f32> {
        let (a, b) = (&a.def.members, &b.def.members);
        if a.is_empty() || b.is_empty() {
            return None;
        }
        let shared = a.iter().filter(|m| b.binary_search(m).is_ok()).count();
        Some(shared as f32 / (a.len() + b.len() - shared) as f32)
    }
    fn describe(&self, a: DefRef, b: DefRef) -> Option<String> {
        Some(format!("{} → {}", only(&a.def.members, &b.def.members), only(&b.def.members, &a.def.members)))
    }
}

const SHOWN_MEMBERS: usize = 4;

/// The first members that `of` has and `other` does not.
fn only(of: &[String], other: &[String]) -> String {
    let own: Vec<&str> = of.iter().filter(|m| !other.contains(m)).map(String::as_str).collect();
    let more = if own.len() > SHOWN_MEMBERS { ", …" } else { "" };
    if own.is_empty() { "none of its own".into() } else { own[..own.len().min(SHOWN_MEMBERS)].join(", ") + more }
}

pub static BUILTIN: &[&dyn Axis] =
    &[&Name, &ExactName, &Scope, &VisibleName, &Kind, &Namespace, &Value, &Fixed, &Exported, &File, &Context, &Members];

pub fn find(name: &str) -> Option<&'static dyn Axis> {
    BUILTIN.iter().copied().find(|a| a.name() == name)
}
