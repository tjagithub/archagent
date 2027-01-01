//! Imports outside module statements: `import("./x")`, the type `import("./x").T` and `import x = require("./x")`.

use oxc_ast::ast::{Expression, ImportExpression, TSExternalModuleReference, TSImportType};
use oxc_ast_visit::{Visit, walk};
use oxc_span::Span;

/// Specifiers with their position and whether only a type is read. A computed specifier names no file, so it is left out.
#[derive(Default)]
pub(crate) struct Nested(pub Vec<(String, Span, bool)>);

impl Nested {
    fn add(&mut self, specifier: Option<&str>, span: Span, type_only: bool) {
        self.0.extend(specifier.map(|s| (s.to_string(), span, type_only)));
    }
}

impl<'a> Visit<'a> for Nested {
    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        match &it.source {
            Expression::StringLiteral(s) => self.add(s.value.as_str(), it.span, false),
            Expression::TemplateLiteral(t) => {
                self.add(t.single_quasi().as_ref().and_then(|s| s.as_str()), it.span, false)
            }
            _ => {}
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.add(it.source.value.as_str(), it.span, true);
        walk::walk_ts_import_type(self, it);
    }

    fn visit_ts_external_module_reference(&mut self, it: &TSExternalModuleReference<'a>) {
        self.add(it.expression.value.as_str(), it.span, false);
    }
}
