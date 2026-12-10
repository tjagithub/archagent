//! Member names of types, classes and enums: the evidence for what a name stands for.

use std::collections::BTreeSet;

use oxc_ast::ast::{
    BindingPattern, Class, ClassElement, MethodDefinition, MethodDefinitionKind, PropertyKey, TSEnumDeclaration,
    TSInterfaceDeclaration, TSSignature, TSType,
};

/// Sorted names, or none when one of them is computed: a partial list would look like another meaning.
fn complete(names: impl Iterator<Item = Option<String>>) -> Vec<String> {
    names.collect::<Option<BTreeSet<_>>>().map(|s| s.into_iter().collect()).unwrap_or_default()
}

fn key(key: &PropertyKey) -> Option<String> {
    Some(key.static_name()?.as_str()?.to_string())
}

fn signatures(items: &[TSSignature]) -> Vec<String> {
    complete(items.iter().filter_map(|s| match s {
        TSSignature::TSPropertySignature(p) => Some(key(&p.key)),
        TSSignature::TSMethodSignature(m) => Some(key(&m.key)),
        _ => None,
    }))
}

pub(crate) fn interface(i: &TSInterfaceDeclaration) -> Vec<String> {
    if i.extends.is_empty() { signatures(&i.body.body) } else { vec![] }
}

/// Only an object type lists its members; unions, intersections and references do not.
pub(crate) fn alias(t: &TSType) -> Vec<String> {
    match t {
        TSType::TSTypeLiteral(l) => signatures(&l.members),
        _ => vec![],
    }
}

pub(crate) fn enumeration(e: &TSEnumDeclaration) -> Vec<String> {
    complete(e.body.members.iter().map(|m| m.id.static_name().as_str().map(str::to_string)))
}

/// `constructor(private readonly x: X)` declares the field `x`.
fn parameter_properties(m: &MethodDefinition) -> Vec<Option<String>> {
    let fields = m.value.params.items.iter().filter(|p| p.has_modifier());
    fields
        .map(|p| match &p.pattern {
            BindingPattern::BindingIdentifier(id) => Some(id.name.to_string()),
            _ => None,
        })
        .collect()
}

pub(crate) fn class(c: &Class) -> Vec<String> {
    if c.heritage.is_some() {
        return vec![];
    }
    complete(c.body.body.iter().flat_map(|element| match element {
        ClassElement::MethodDefinition(m) if m.kind == MethodDefinitionKind::Constructor => parameter_properties(m),
        _ => element.property_key().filter(|k| !k.is_private_identifier()).map(key).into_iter().collect(),
    }))
}
