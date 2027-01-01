//! Walks one parsed file: definitions, `use` trees, and paths that name another module or crate.

use std::collections::{BTreeMap, BTreeSet};

use archagent_core::facts::{Def, DefKind, FileFacts, Import, Symbol};
use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, ImplItem, Item, TraitItem, UseTree, Visibility};

use crate::members;

const MAX_VALUE: usize = 200;

pub(crate) fn facts(file: &syn::File, src: &str) -> FileFacts {
    let mut c = Collector {
        src,
        facts: FileFacts::default(),
        aliases: BTreeMap::new(),
        mods: BTreeSet::new(),
        seen: BTreeSet::new(),
        reexport: false,
    };
    c.items(&file.items);
    c.local_uses();
    c.visit_file(file);
    c.facts
}

struct Collector<'s> {
    src: &'s str,
    facts: FileFacts,
    /// Names brought in by `use`, and the path each stands for.
    aliases: BTreeMap<String, String>,
    /// Modules declared in this file.
    mods: BTreeSet<String>,
    seen: BTreeSet<String>,
    /// The `use` being read is visible outside its module.
    reexport: bool,
}

fn line(span: Span) -> u32 {
    span.start().line as u32
}

fn is_test(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| a.path().is_ident("cfg") && a.parse_args::<syn::Meta>().is_ok_and(|m| m.path().is_ident("test")))
}

impl Collector<'_> {
    fn import(&mut self, spec: String, at: u32) {
        if self.seen.insert(spec.clone()) {
            self.facts.imports.push(Import {
                specifier: spec,
                line: at,
                names: None,
                reexport: self.reexport,
                type_only: false,
            });
        }
    }

    /// A raw identifier loses its `r#`, so a symbol name never holds `#` (the scope separator).
    fn symbol(&mut self, name: String, span: Span) {
        let name = name.replace("r#", "");
        self.facts.symbols.push(Symbol { name, line: line(span), end: span.end().line as u32 });
    }

    /// Functions and constants of an `impl` block, as `Type.name`; a trait's methods with a default body too.
    fn members(&mut self, item: &Item) {
        let ty = match item {
            Item::Impl(i) => match &*i.self_ty {
                syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
                _ => None,
            },
            Item::Trait(t) => Some(t.ident.to_string()),
            _ => None,
        };
        let Some(ty) = ty else { return };
        let named: Vec<(String, Span)> = match item {
            Item::Impl(i) => (i.items.iter())
                .filter_map(|m| match m {
                    ImplItem::Fn(f) => Some((f.sig.ident.to_string(), m.span())),
                    ImplItem::Const(c) => Some((c.ident.to_string(), m.span())),
                    _ => None,
                })
                .collect(),
            Item::Trait(t) => (t.items.iter())
                .filter_map(|m| match m {
                    TraitItem::Fn(f) if f.default.is_some() => Some((f.sig.ident.to_string(), m.span())),
                    _ => None,
                })
                .collect(),
            _ => vec![],
        };
        named.into_iter().for_each(|(name, span)| self.symbol(format!("{ty}.{name}"), span));
    }

    fn def(&mut self, name: String, kind: DefKind, span: Span, vis: &Visibility, value: Option<&syn::Expr>) {
        self.symbol(name.clone(), span);
        let exported = !matches!(vis, Visibility::Inherited);
        let value = value.and_then(|e| self.src.get(e.span().byte_range())).map(|t| {
            let text = t.split_whitespace().collect::<Vec<_>>().join(" ");
            text.chars().take(MAX_VALUE).collect()
        });
        // The compiler evaluates every `const` and `static`.
        let fixed = value.is_some();
        self.facts.defs.push(Def { name, kind, line: line(span), exported, value, fixed, members: vec![] });
    }

    /// A definition that lists its members.
    fn typed(&mut self, ident: &syn::Ident, kind: DefKind, span: Span, vis: &Visibility, members: Vec<String>) {
        self.symbol(ident.to_string(), span);
        let exported = !matches!(vis, Visibility::Inherited);
        self.facts.defs.push(Def {
            name: ident.to_string(),
            kind,
            line: line(span),
            exported,
            value: None,
            fixed: false,
            members,
        });
    }

    /// Top-level items, and those of inline modules outside tests.
    fn items(&mut self, items: &[Item]) {
        for item in items {
            let span = item.span();
            self.members(item);
            match item {
                Item::Use(u) => {
                    self.reexport = !matches!(u.vis, Visibility::Inherited);
                    self.use_tree(&u.tree, String::new(), line(span));
                    self.reexport = false;
                }
                Item::Mod(m) if !is_test(&m.attrs) => {
                    self.mods.insert(m.ident.to_string());
                    if let Some((_, inner)) = &m.content {
                        self.items(inner);
                    }
                }
                Item::Fn(f) => self.def(f.sig.ident.to_string(), DefKind::Function, span, &f.vis, None),
                Item::Struct(s) => self.typed(&s.ident, DefKind::Struct, span, &s.vis, members::fields(&s.fields)),
                Item::Union(u) => self.typed(&u.ident, DefKind::Struct, span, &u.vis, members::named(&u.fields.named)),
                Item::Enum(e) => self.typed(&e.ident, DefKind::Enum, span, &e.vis, members::variants(e)),
                Item::Trait(t) => self.typed(&t.ident, DefKind::Trait, span, &t.vis, members::items(t)),
                Item::Type(t) => self.def(t.ident.to_string(), DefKind::Type, span, &t.vis, None),
                Item::Const(c) => self.def(c.ident.to_string(), DefKind::Const, span, &c.vis, Some(&c.expr)),
                Item::Static(s) => self.def(s.ident.to_string(), DefKind::Variable, span, &s.vis, Some(&s.expr)),
                _ => {}
            }
        }
    }

    fn use_tree(&mut self, tree: &UseTree, prefix: String, at: u32) {
        let join = |name: &str| if prefix.is_empty() { name.to_string() } else { format!("{prefix}::{name}") };
        match tree {
            UseTree::Path(p) => self.use_tree(&p.tree, join(&p.ident.to_string()), at),
            UseTree::Name(n) if n.ident == "self" => {
                if let Some(last) = prefix.rsplit("::").next() {
                    self.aliases.insert(last.to_string(), prefix.clone());
                }
                self.import(prefix.clone(), at);
            }
            UseTree::Name(n) => {
                let full = join(&n.ident.to_string());
                self.aliases.insert(n.ident.to_string(), full.clone());
                self.import(full, at);
            }
            UseTree::Rename(r) => {
                let full = join(&r.ident.to_string());
                self.aliases.insert(r.rename.to_string(), full.clone());
                self.import(full, at);
            }
            UseTree::Glob(_) => self.import(prefix.clone(), at),
            UseTree::Group(g) => g.items.iter().for_each(|t| self.use_tree(t, prefix.clone(), at)),
        }
    }

    /// `use child::X` names a module declared here: spell it `self::child::X`, as paths in code are.
    fn local_uses(&mut self) {
        let mods = &self.mods;
        let local = |s: &mut String| {
            if s.split("::").next().is_some_and(|f| mods.contains(f)) {
                *s = format!("self::{s}");
            }
        };
        self.facts.imports.iter_mut().for_each(|i| local(&mut i.specifier));
        self.aliases.values_mut().for_each(local);
        self.seen = self.facts.imports.iter().map(|i| i.specifier.clone()).collect();
    }

    /// A path of two or more segments that leaves this file, spelled from `crate`, `self`, `super` or a crate name.
    fn qualified(&self, path: &syn::Path) -> Option<String> {
        if path.segments.len() < 2 {
            return None;
        }
        let segs: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        let (first, rest) = (segs[0].as_str(), segs[1..].join("::"));
        if path.leading_colon.is_some() || matches!(first, "crate" | "self" | "super") {
            return Some(segs.join("::"));
        }
        // An upper-case first segment is a type in scope, such as `Self` or an enum: its items live with it.
        if !first.starts_with(|c: char| c.is_ascii_lowercase()) {
            return None;
        }
        if let Some(full) = self.aliases.get(first) {
            return Some(format!("{full}::{rest}"));
        }
        Some(if self.mods.contains(first) { format!("self::{}", segs.join("::")) } else { segs.join("::") })
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_test(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_use(&mut self, _: &'ast syn::ItemUse) {}

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if let Some(spec) = self.qualified(path) {
            self.import(spec, line(path.span()));
        }
        visit::visit_path(self, path);
    }
}
