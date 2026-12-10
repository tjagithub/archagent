//! Member names of structs, enums and traits: the evidence for what a name stands for.

use syn::punctuated::Punctuated;
use syn::{Field, Fields, ItemEnum, ItemTrait, Token, TraitItem};

fn sorted(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.collect();
    names.sort_unstable();
    names.dedup();
    names
}

pub(crate) fn named(fields: &Punctuated<Field, Token![,]>) -> Vec<String> {
    sorted(fields.iter().filter_map(|f| f.ident.as_ref()).map(|i| i.to_string()))
}

pub(crate) fn fields(fields: &Fields) -> Vec<String> {
    match fields {
        Fields::Named(f) => named(&f.named),
        Fields::Unnamed(_) | Fields::Unit => vec![],
    }
}

pub(crate) fn variants(e: &ItemEnum) -> Vec<String> {
    sorted(e.variants.iter().map(|v| v.ident.to_string()))
}

/// Empty for a trait with supertraits: its own items are only part of it.
pub(crate) fn items(t: &ItemTrait) -> Vec<String> {
    if !t.supertraits.is_empty() {
        return vec![];
    }
    sorted(t.items.iter().filter_map(|i| match i {
        TraitItem::Fn(f) => Some(f.sig.ident.to_string()),
        TraitItem::Type(t) => Some(t.ident.to_string()),
        TraitItem::Const(c) => Some(c.ident.to_string()),
        _ => None,
    }))
}
