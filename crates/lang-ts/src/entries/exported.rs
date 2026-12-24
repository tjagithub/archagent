//! The parameters of what a file exports: functions, and the public methods of classes.

use std::collections::BTreeSet;

use archagent_core::facts::EntryKind;
use oxc_ast::ast::*;

use super::found::Found;

pub(super) fn parameters(program: &Program, found: &mut Found) {
    let listed = listed(program);
    for statement in &program.body {
        match statement.as_module_declaration() {
            Some(ModuleDeclaration::ExportDeclaration(e)) => declaration(&e.declaration, None, found),
            Some(ModuleDeclaration::ExportDefaultDeclaration(e)) => match &e.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                    function(f.id.as_ref().map_or("default", |id| id.name.as_str()), &f.params, found);
                }
                ExportDefaultDeclarationKind::ClassDeclaration(c) => class(c, found),
                other => {
                    if let Some(expr) = other.as_expression() {
                        value("default", expr, found);
                    }
                }
            },
            _ => {
                if let Some(declared) = statement.as_declaration() {
                    declaration(declared, Some(&listed), found);
                }
            }
        }
    }
}

/// Local names that `export { … }` and `export default name` pass on.
fn listed<'a>(program: &'a Program) -> BTreeSet<&'a str> {
    let mut out = BTreeSet::new();
    for statement in &program.body {
        match statement.as_module_declaration() {
            Some(ModuleDeclaration::ExportNamedDeclaration(e)) => {
                out.extend(e.specifiers.iter().filter_map(|s| match &s.local {
                    ModuleExportName::IdentifierName(n) => Some(n.name.as_str()),
                    ModuleExportName::IdentifierReference(n) => Some(n.name.as_str()),
                    ModuleExportName::StringLiteral(_) => None,
                }));
            }
            Some(ModuleDeclaration::ExportDefaultDeclaration(e)) => {
                if let Some(Expression::Identifier(id)) = e.declaration.as_expression() {
                    out.insert(id.name.as_str());
                }
            }
            _ => {}
        }
    }
    out
}

/// `only` limits a declaration that is not exported where it stands to the names listed elsewhere.
fn declaration(declared: &Declaration, only: Option<&BTreeSet<&str>>, found: &mut Found) {
    let wanted = |name: &str| only.is_none_or(|names| names.contains(name));
    match declared {
        Declaration::FunctionDeclaration(f) => {
            if let Some(id) = f.id.as_ref().filter(|id| wanted(id.name.as_str())) {
                function(id.name.as_str(), &f.params, found);
            }
        }
        Declaration::VariableDeclaration(v) => {
            for d in &v.declarations {
                // A declared type gives the parameters theirs, which the checker reports at the name.
                if let (BindingPattern::BindingIdentifier(id), Some(init)) = (&d.id, &d.init)
                    && wanted(id.name.as_str())
                {
                    value(id.name.as_str(), init, found);
                }
            }
        }
        Declaration::ClassDeclaration(c) if c.id.as_ref().is_some_and(|id| wanted(id.name.as_str())) => {
            class(c, found);
        }
        _ => {}
    }
}

fn value(name: &str, expr: &Expression, found: &mut Found) {
    match expr {
        Expression::ArrowFunctionExpression(f) => function(name, &f.params, found),
        Expression::FunctionExpression(f) => function(name, &f.params, found),
        _ => {}
    }
}

fn class(class: &Class, found: &mut Found) {
    let name = class.id.as_ref().map_or("default", |id| id.name.as_str());
    for element in &class.body.body {
        let ClassElement::MethodDefinition(m) = element else { continue };
        let private = m.key.is_private_identifier() || m.accessibility == Some(TSAccessibility::Private);
        let key = m.key.static_name().filter(|_| !private);
        if let Some(method) = key.as_ref().and_then(|k| k.as_str()) {
            function(&format!("{name}.{method}"), &m.value.params, found);
        }
    }
}

/// A rest parameter is an array, never `any` itself.
fn function(name: &str, params: &FormalParameters, found: &mut Found) {
    for parameter in &params.items {
        for id in parameter.pattern.get_binding_identifiers() {
            let name = format!("{name}({})", id.name);
            found.add(EntryKind::Parameter, name, None, None, id.span.start);
        }
    }
}
