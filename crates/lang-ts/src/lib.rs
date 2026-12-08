//! TypeScript and JavaScript facts: imports, top-level definitions and complexity.
//! Parsing uses oxc. Complexity uses cccc-es, which shares the same parser.

use std::path::Path;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    BindingPattern, Declaration, ExportDefaultDeclarationKind, Expression, ModuleDeclaration, Statement,
    VariableDeclarationKind,
};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType, Span};
use serde::Serialize;

pub const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

pub fn is_source(path: &str) -> bool {
    !path.ends_with(".d.ts")
        && Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e))
}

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
}

#[derive(Debug, Clone, Serialize)]
pub struct Def {
    pub name: String,
    pub kind: DefKind,
    pub line: u32,
    pub exported: bool,
    /// Initializer source with whitespace collapsed, for constants and variables.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Import {
    pub specifier: String,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct FnMetric {
    pub name: String,
    pub kind: String,
    pub line: u32,
    pub cognitive: u32,
    pub cyclomatic: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FileFacts {
    pub imports: Vec<Import>,
    pub defs: Vec<Def>,
    pub functions: Vec<FnMetric>,
    pub parse_errors: Vec<String>,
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
    fn def(&mut self, name: &str, kind: DefKind, span: Span, exported: bool, value: Option<String>) {
        let line = self.lines.line(span);
        self.facts.defs.push(Def { name: name.into(), kind, line, exported, value });
    }

    fn import(&mut self, specifier: Option<&str>, span: Span) {
        if let Some(specifier) = specifier {
            let line = self.lines.line(span);
            self.facts.imports.push(Import { specifier: specifier.into(), line });
        }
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
                        let value = d.init.as_ref().and_then(|e| value_text(self.src, e));
                        self.def(id.name.as_str(), kind, d.span, exported, value);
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
                    self.def(id.name.as_str(), DefKind::Class, c.span, exported, None);
                }
            }
            Declaration::TSInterfaceDeclaration(i) => {
                self.def(i.id.name.as_str(), DefKind::Interface, i.span, exported, None)
            }
            Declaration::TSTypeAliasDeclaration(t) => {
                self.def(t.id.name.as_str(), DefKind::Type, t.span, exported, None)
            }
            Declaration::TSEnumDeclaration(e) => self.def(e.id.name.as_str(), DefKind::Enum, e.span, exported, None),
            _ => {}
        }
    }

    fn statement(&mut self, stmt: &Statement) {
        if let Some(decl) = stmt.as_declaration() {
            return self.declaration(decl, false);
        }
        let Some(module) = stmt.as_module_declaration() else { return };
        match module {
            ModuleDeclaration::ImportDeclaration(i) => self.import(i.source.value.as_str(), i.span),
            ModuleDeclaration::ExportAllDeclaration(e) => self.import(e.source.value.as_str(), e.span),
            ModuleDeclaration::ExportFromDeclaration(e) => self.import(e.source.value.as_str(), e.span),
            ModuleDeclaration::ExportDeclaration(e) => self.declaration(&e.declaration, true),
            ModuleDeclaration::ExportDefaultDeclaration(e) => match &e.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(f) => {
                    let name = f.id.as_ref().map_or("default", |id| id.name.as_str());
                    self.def(name, DefKind::Function, f.span, true, None);
                }
                ExportDefaultDeclarationKind::ClassDeclaration(c) => {
                    let name = c.id.as_ref().map_or("default", |id| id.name.as_str());
                    self.def(name, DefKind::Class, c.span, true, None);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

pub fn analyze(path: &str, src: &str) -> FileFacts {
    let allocator = Allocator::default();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let ret = Parser::new(&allocator, src, source_type).parse();
    let mut c = Collector { src, lines: Lines::new(src), facts: FileFacts::default() };
    for stmt in &ret.program.body {
        c.statement(stmt);
    }
    c.facts.parse_errors = ret.diagnostics.iter().map(|e| e.to_string()).collect();

    let report = cccc_es::analyze_source(Path::new(path), src);
    cccc_core::report::for_each_function(&report.functions, &mut |f| {
        c.facts.functions.push(FnMetric {
            name: f.name.clone(),
            kind: f.kind.clone(),
            line: f.line,
            cognitive: f.cognitive,
            cyclomatic: f.cyclomatic,
        });
    });
    c.facts
}

#[cfg(test)]
mod tests;
