//! TypeScript and JavaScript facts: imports, top-level definitions and complexity.
//! Parsing uses oxc. Complexity uses cccc-es, which shares the same parser.

use std::cell::RefCell;
use std::path::Path;

use archagent_core::facts::{Def, DefKind, FileFacts, FnMetric, Import, Symbol};
use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingPattern, Class, Declaration, ExportDefaultDeclarationKind, Expression, ImportDeclarationSpecifier,
    ModuleDeclaration, Statement, TSInterfaceDeclaration, VariableDeclarationKind,
};
use oxc_ast_visit::Visit;
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};

pub use entries::entries;

pub const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

pub fn is_source(path: &str) -> bool {
    manifest::is_manifest(path)
        || tsconfig::is_tsconfig(path)
        || !path.ends_with(".d.ts")
            && Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e))
}

struct Lines(Vec<u32>);

impl Lines {
    fn new(src: &str) -> Self {
        let starts = std::iter::once(0).chain(src.match_indices('\n').map(|(i, _)| i as u32 + 1)).collect();
        Self(starts)
    }

    fn line(&self, span: Span) -> u32 {
        self.0.partition_point(|s| *s <= span.start) as u32
    }

    /// The line of the span's last character.
    fn end(&self, span: Span) -> u32 {
        self.0.partition_point(|s| *s <= span.end.saturating_sub(1).max(span.start)) as u32
    }
}

const MAX_VALUE: usize = 200;

fn value_text(src: &str, expr: &Expression) -> Option<String> {
    let span = expr.span();
    let text = src.get(span.start as usize..span.end as usize)?;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(text.chars().take(MAX_VALUE).collect())
}

struct Collector<'s> {
    src: &'s str,
    lines: Lines,
    facts: FileFacts,
}

impl Collector<'_> {
    fn symbol(&mut self, name: String, span: Span) {
        let (line, end) = (self.lines.line(span), self.lines.end(span));
        self.facts.symbols.push(Symbol { name, line, end });
    }

    /// A class and each member it names: `Class.member`.
    fn class(&mut self, name: &str, class: &Class) {
        for element in &class.body.body {
            let key = element.property_key().filter(|k| !k.is_private_identifier()).and_then(|k| k.static_name());
            if let Some(key) = key.as_ref().and_then(|k| k.as_str()) {
                self.symbol(format!("{name}.{key}"), element.span());
            }
        }
    }

    fn def(&mut self, name: &str, kind: DefKind, span: Span, exported: bool, init: Option<&Expression>) {
        self.symbol(name.into(), span);
        let line = self.lines.line(span);
        let known = |n: &str| {
            self.facts
                .defs
                .iter()
                .any(|d| d.name == n && (d.kind == DefKind::Enum || d.kind == DefKind::Const && d.fixed))
        };
        let fixed = init.is_some_and(|e| fixed::fixed(e, &known));
        let value = init.and_then(|e| value_text(self.src, e));
        self.facts.defs.push(Def { name: name.into(), kind, line, exported, value, fixed, members: vec![] });
    }

    /// A definition that lists its members.
    fn typed(&mut self, name: &str, kind: DefKind, span: Span, exported: bool, members: Vec<String>) {
        self.symbol(name.into(), span);
        let line = self.lines.line(span);
        self.facts.defs.push(Def { name: name.into(), kind, line, exported, value: None, fixed: false, members });
    }

    fn interface(&mut self, i: &TSInterfaceDeclaration, exported: bool) {
        self.typed(i.id.name.as_str(), DefKind::Interface, i.span, exported, members::interface(i));
    }

    /// Without a bundler query: `./w.ts?worker` depends on `./w.ts`.
    fn import(&mut self, specifier: Option<&str>, span: Span, names: Option<Vec<String>>, type_only: bool) {
        if let Some(specifier) = specifier.and_then(|s| s.split('?').next()) {
            let line = self.lines.line(span);
            self.facts.imports.push(Import { specifier: specifier.into(), line, names, reexport: false, type_only });
        }
    }

    fn reexport(&mut self, specifier: Option<&str>, span: Span, names: Option<Vec<String>>, type_only: bool) {
        let known = self.facts.imports.len();
        self.import(specifier, span, names, type_only);
        self.facts.imports[known..].iter_mut().for_each(|i| i.reexport = true);
    }

    fn declaration(&mut self, decl: &Declaration, exported: bool) {
        match decl {
            Declaration::VariableDeclaration(v) => {
                let kind = match v.kind {
                    VariableDeclarationKind::Const => DefKind::Const,
                    _ => DefKind::Variable,
                };
                for d in &v.declarations {
                    if let BindingPattern::BindingIdentifier(id) = &d.id {
                        self.def(id.name.as_str(), kind, d.span, exported, d.init.as_ref());
                    }
                }
            }
            Declaration::FunctionDeclaration(f) => {
                if let Some(id) = &f.id {
                    self.def(id.name.as_str(), DefKind::Function, f.span, exported, None);
                }
            }
            Declaration::ClassDeclaration(c) => {
                if let Some(id) = &c.id {
                    self.typed(id.name.as_str(), DefKind::Class, c.span, exported, members::class(c));
                    self.class(id.name.as_str(), c);
                }
            }
            Declaration::TSInterfaceDeclaration(i) => self.interface(i, exported),
            Declaration::TSTypeAliasDeclaration(t) => {
                self.typed(t.id.name.as_str(), DefKind::Type, t.span, exported, members::alias(&t.type_annotation))
            }
            Declaration::TSEnumDeclaration(e) => {
                self.typed(e.id.name.as_str(), DefKind::Enum, e.span, exported, members::enumeration(e))
            }
            _ => {}
        }
    }

    fn statement(&mut self, stmt: &Statement) {
        if let Some(decl) = stmt.as_declaration() {
            return self.declaration(decl, false);
        }
        let Some(module) = stmt.as_module_declaration() else { return };
        match module {
            ModuleDeclaration::ImportDeclaration(i) => {
                let names = i.specifiers.as_ref().map_or(vec![], |s| bound(s));
                let type_only = i.import_kind.is_type() || i.specifiers.as_ref().is_some_and(|s| only_types(s));
                self.import(i.source.value.as_str(), i.span, Some(names), type_only);
            }
            ModuleDeclaration::ExportAllDeclaration(e) => {
                let names = e.exported.as_ref().map(|_| vec![]);
                self.reexport(e.source.value.as_str(), e.span, names, e.export_kind.is_type());
            }
            // Re-exported names are not bound in this file.
            ModuleDeclaration::ExportFromDeclaration(e) => {
                let inline = !e.specifiers.is_empty() && e.specifiers.iter().all(|s| s.export_kind.is_type());
                self.reexport(e.source.value.as_str(), e.span, Some(vec![]), e.export_kind.is_type() || inline);
            }
            ModuleDeclaration::ExportDeclaration(e) => self.declaration(&e.declaration, true),
            ModuleDeclaration::ExportDefaultDeclaration(e) => match &e.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                    let name = f.id.as_ref().map_or("default", |id| id.name.as_str());
                    self.def(name, DefKind::Function, f.span, true, None);
                }
                ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                    // Unnamed default classes share no name, so their members say nothing about one.
                    let Some(id) = &c.id else { return self.def("default", DefKind::Class, c.span, true, None) };
                    self.typed(id.name.as_str(), DefKind::Class, c.span, true, members::class(c));
                    self.class(id.name.as_str(), c);
                }
                ExportDefaultDeclarationKind::TSInterfaceDeclaration(i) => self.interface(i, true),
                _ => {}
            },
            _ => {}
        }
    }
}

/// `import { type A, type B }`: every name is marked as a type.
fn only_types(specifiers: &[ImportDeclarationSpecifier]) -> bool {
    let marked = |s: &_| matches!(s, ImportDeclarationSpecifier::ImportSpecifier(s) if s.import_kind.is_type());
    !specifiers.is_empty() && specifiers.iter().all(marked)
}

/// Names an import binds as they are spelled in the source module: not namespaces, nor renamed imports.
fn bound(specifiers: &[ImportDeclarationSpecifier]) -> Vec<String> {
    let name = |s: &ImportDeclarationSpecifier| match s {
        ImportDeclarationSpecifier::ImportSpecifier(s) => {
            let imported = s.imported.name();
            (imported == s.local.name).then(|| imported.to_string())
        }
        ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => Some(s.local.name.to_string()),
        ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => None,
    };
    specifiers.iter().filter_map(name).collect()
}

/// An arena grown past this by one large file is dropped, so no thread keeps it for its lifetime.
const KEEP_ARENA: usize = 1 << 20;

thread_local! {
    /// One parse arena per thread, reset after each file instead of allocated anew.
    static ARENA: RefCell<Allocator> = RefCell::new(Allocator::default());
}

fn collect(allocator: &Allocator, path: &str, src: &str) -> (FileFacts, Vec<String>) {
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let ret = Parser::new(allocator, src, source_type).parse();
    let mut c = Collector { src, lines: Lines::new(src), facts: FileFacts::default() };
    for stmt in &ret.program.body {
        c.statement(stmt);
    }
    let mut nested = nested::Nested::default();
    nested.visit_program(&ret.program);
    for (specifier, span, type_only) in nested.0 {
        c.import(Some(&specifier), span, Some(vec![]), type_only);
    }
    c.facts.imports.sort_by_key(|i| i.line);
    c.facts.parse_errors = ret.diagnostics.iter().map(|e| e.to_string()).collect();
    (c.facts, names::labels(&ret.program))
}

pub fn analyze(path: &str, src: &str) -> FileFacts {
    if manifest::is_manifest(path) {
        return manifest::analyze(src);
    }
    if tsconfig::is_tsconfig(path) {
        return tsconfig::analyze(src);
    }
    let (mut facts, labels) = ARENA.with_borrow_mut(|arena| {
        let collected = collect(arena, path, src);
        if arena.capacity() > KEEP_ARENA {
            *arena = Allocator::default();
        } else {
            arena.reset();
        }
        collected
    });
    // cccc parses again in its own arena; ours is reset by then.
    let report = cccc_es::analyze_source(Path::new(path), src);
    cccc_core::report::for_each_function(&report.functions, &mut |f| {
        facts.functions.push(FnMetric {
            name: f.name.clone(),
            kind: f.kind.clone(),
            line: f.line,
            cognitive: f.cognitive,
            cyclomatic: f.cyclomatic,
        });
    });
    // Both walk the file outer before inner, so they pair up unless cccc gave up on it.
    if labels.len() == facts.functions.len() {
        for (f, label) in facts.functions.iter_mut().zip(labels).filter(|(f, _)| f.name == "<anonymous>") {
            f.name = label;
        }
    }
    facts
}

mod entries;
mod fixed;
mod manifest;
mod members;
mod names;
mod nested;
pub mod server;
pub use tsconfig::is_tsconfig;
#[cfg(test)]
mod tests;
mod tsconfig;
