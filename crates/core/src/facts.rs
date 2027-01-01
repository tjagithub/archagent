//! What a language adapter reports about one file. The rules read only these facts.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DefKind {
    Const,
    Variable,
    Function,
    Class,
    Interface,
    Type,
    Enum,
    Struct,
    Trait,
}

#[derive(Debug, Clone, Serialize)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    pub line: u32,
    pub exported: bool,
    /// Initializer source with whitespace collapsed, for constants and variables.
    pub value: Option<String>,
    /// The value is the same on every run: no calls, parameters or imported names in it.
    pub fixed: bool,
    /// Sorted field, method and variant names. Empty when there are none, or when the list would be incomplete.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
}

/// The lines of one definition, or of one member with a body as `Type.member`; claims on symbols use them (ADR 18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Symbol {
    pub name: String,
    pub line: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct Import {
    pub specifier: String,
    pub line: u32,
    /// Names it binds unqualified in the importing file; `None` when unknown or all (`export *`, Rust).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub names: Option<Vec<String>>,
    /// `export … from` or a visible `use`: files that import this one can reach the target through it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reexport: bool,
    /// Written as types only (`import type`), so it is gone after compilation.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub type_only: bool,
}

/// tsconfig settings that move imports: `extends`, `compilerOptions.baseUrl` and `compilerOptions.paths`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TsConfig {
    pub extends: Vec<String>,
    pub base_url: Option<String>,
    /// `None` when unset, so an extended config's mapping applies.
    pub paths: Option<Vec<(String, Vec<String>)>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FnMetric {
    pub name: String,
    pub kind: String,
    pub line: u32,
    pub cognitive: u32,
    pub cyclomatic: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A name an import binds.
    Import,
    /// A name that takes the result of a call into an import or a global.
    Result,
    /// A parameter of an exported function or method.
    Parameter,
}

/// A place where a value enters a file, whose type a type rule may ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: EntryKind,
    /// The bound name; for a parameter, `function(name)`.
    pub name: String,
    /// The specifier the value comes from; `None` for a global and for a parameter.
    pub from: Option<String>,
    /// For `Result`: what is called, as written.
    pub callee: Option<String>,
    pub line: u32,
    /// Of the name, in UTF-16 units, as TypeScript counts.
    pub position: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FileFacts {
    pub imports: Vec<Import>,
    pub defs: Vec<Def>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<Symbol>,
    pub functions: Vec<FnMetric>,
    pub parse_errors: Vec<String>,
    /// For a Cargo manifest: the library crate name it declares, as code spells it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// For a `package.json`: each export subpath (`.`, `./mini`, `./*`) with its targets in condition order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<(String, Vec<String>)>,
    /// For a `package.json`: each `imports` subpath (`#x`, `#x/*`) with its targets in condition order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subpath_imports: Vec<(String, Vec<String>)>,
    /// For a `tsconfig.json` or `jsconfig.json`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tsconfig: Option<TsConfig>,
    /// For a Markdown document.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<Box<crate::doc::Doc>>,
}
