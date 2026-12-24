//! Where values enter a file: imports, results of calls outward, parameters of exported functions.

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::facts::{Entry, EntryKind};
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};

pub fn entries(path: &str, src: &str) -> Vec<Entry> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, src, SourceType::from_path(path).unwrap_or_default()).parse();
    let mut found = Found { src, out: Vec::new() };
    let mut imports = BTreeMap::new();
    for statement in &ret.program.body {
        if let Some(ModuleDeclaration::ImportDeclaration(i)) = statement.as_module_declaration() {
            found.import(i, &mut imports);
        }
    }
    let mut declared = Declared::default();
    declared.visit_program(&ret.program);
    Calls { found: &mut found, imports: &imports, declared: &declared.0 }.visit_program(&ret.program);
    exported::parameters(&ret.program, &mut found);
    found.out.sort_by_key(|e| e.position);
    found.out
}

struct Found<'s> {
    src: &'s str,
    out: Vec<Entry>,
}

impl Found<'_> {
    fn add(&mut self, kind: EntryKind, name: String, from: Option<&str>, callee: Option<String>, at: u32) {
        let before = &self.src[..at as usize];
        let line = before.matches('\n').count() as u32 + 1;
        let position = before.encode_utf16().count() as u32;
        let from = from.map(str::to_string);
        self.out.push(Entry { kind, name, from, callee, line, position });
    }

    /// Each value an import binds; `imports` maps the local name to the specifier.
    fn import(&mut self, i: &ImportDeclaration, imports: &mut BTreeMap<String, String>) {
        let Some(from) = i.source.value.as_str() else { return };
        for specifier in i.specifiers.iter().flatten() {
            let (local, type_only) = match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(s) => (&s.local, s.import_kind.is_type()),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => (&s.local, false),
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => (&s.local, false),
            };
            imports.insert(local.name.to_string(), from.to_string());
            if !type_only && !i.import_kind.is_type() {
                self.add(EntryKind::Import, local.name.to_string(), Some(from), None, local.span.start);
            }
        }
    }
}

/// Every name the file binds, at any depth: a call rooted elsewhere is a call to a global.
#[derive(Default)]
struct Declared(BTreeSet<String>);

impl<'a> Visit<'a> for Declared {
    fn visit_binding_identifier(&mut self, id: &BindingIdentifier<'a>) {
        self.0.insert(id.name.to_string());
    }
}

/// The name a call chain starts at, such as `JSON` in `JSON.parse(x)`.
fn root<'e>(expr: &'e Expression) -> Option<&'e str> {
    match expr {
        Expression::Identifier(id) => Some(id.name.as_str()),
        Expression::StaticMemberExpression(m) => root(&m.object),
        Expression::ComputedMemberExpression(m) => root(&m.object),
        Expression::CallExpression(c) => root(&c.callee),
        Expression::ParenthesizedExpression(p) => root(&p.expression),
        Expression::TSNonNullExpression(e) => root(&e.expression),
        _ => None,
    }
}

/// The call an initializer takes its value from. A cast is accepted, so it is not looked through.
fn call<'e, 'a>(expr: &'e Expression<'a>) -> Option<&'e CallExpression<'a>> {
    match expr {
        Expression::CallExpression(c) => Some(c),
        Expression::AwaitExpression(a) => call(&a.argument),
        Expression::ParenthesizedExpression(p) => call(&p.expression),
        Expression::TSNonNullExpression(e) => call(&e.expression),
        _ => None,
    }
}

struct Calls<'f, 's> {
    found: &'f mut Found<'s>,
    imports: &'f BTreeMap<String, String>,
    declared: &'f BTreeSet<String>,
}

impl<'a> Visit<'a> for Calls<'_, '_> {
    fn visit_variable_declarator(&mut self, d: &VariableDeclarator<'a>) {
        walk::walk_variable_declarator(self, d);
        let Some(call) = d.init.as_ref().and_then(call) else { return };
        let Some(root) = root(&call.callee) else { return };
        let from = self.imports.get(root).map(String::as_str);
        if from.is_none() && self.declared.contains(root) {
            return;
        }
        let span = call.callee.span();
        let callee = self.found.src[span.start as usize..span.end as usize].to_string();
        for id in d.id.get_binding_identifiers() {
            let name = id.name.to_string();
            self.found.add(EntryKind::Result, name, from, Some(callee.clone()), id.span.start);
        }
    }
}

mod exported;
#[cfg(test)]
mod tests;
