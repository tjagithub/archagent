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

pub static BUILTIN: &[&dyn Axis] = &[&Name, &Scope, &Kind, &Value];

pub fn find(name: &str) -> Option<&'static dyn Axis> {
    BUILTIN.iter().copied().find(|a| a.name() == name)
}
