//! The entries of one file as they are collected.

use std::collections::BTreeMap;

use archagent_core::facts::{Entry, EntryKind};
use oxc_ast::ast::*;

pub(super) struct Found<'s> {
    pub src: &'s str,
    pub out: Vec<Entry>,
}

impl Found<'_> {
    pub fn add(&mut self, kind: EntryKind, name: String, from: Option<&str>, callee: Option<String>, at: u32) {
        let before = &self.src[..at as usize];
        let line = before.matches('\n').count() as u32 + 1;
        let position = before.encode_utf16().count() as u32;
        let from = from.map(str::to_string);
        self.out.push(Entry { kind, name, from, callee, line, position });
    }

    /// Each value an import binds; `imports` maps the local name to the specifier.
    pub fn import(&mut self, i: &ImportDeclaration, imports: &mut BTreeMap<String, String>) {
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
