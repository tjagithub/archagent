//! Labels for functions that have no name of their own, taken from where they stand: `items.map(ƒ)`, `foo()`.
//! A label does not count the functions before it, so adding a callback elsewhere renames nothing.

use std::collections::HashMap;

use oxc_ast::ast::{
    Argument, ArrowFunctionExpression, AssignmentExpression, AssignmentTarget, BindingPattern, CallExpression,
    ExportDefaultDeclaration, Expression, Function, JSXAttribute, JSXAttributeName, JSXAttributeValue,
    MethodDefinition, NewExpression, ObjectProperty, Program, PropertyDefinition, PropertyKey, ReturnStatement,
    VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_span::GetSpan;
use oxc_syntax::scope::ScopeFlags;

enum Hint {
    /// A label that is complete as it is.
    Own(String),
    /// A place inside the enclosing function, whose label goes first.
    Within(String),
}

#[derive(Default)]
struct Labels {
    /// What a parent says about the function that starts at a given offset.
    hints: HashMap<u32, Hint>,
    scope: Vec<String>,
    out: Vec<String>,
}

/// One label per function of the file, outer before inner, in source order.
pub(crate) fn labels(program: &Program) -> Vec<String> {
    let mut labels = Labels::default();
    labels.visit_program(program);
    labels.out
}

fn function_start(expr: &Expression) -> Option<u32> {
    let inner = expr.get_inner_expression();
    matches!(inner, Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_))
        .then(|| inner.span().start)
}

fn key_name(key: &PropertyKey) -> Option<String> {
    key.static_name().and_then(|n| n.as_str().map(String::from))
}

/// A callee as written, without its arguments: `items.map`, `foo()`, `this.load`.
fn written(expr: &Expression) -> Option<String> {
    match expr.get_inner_expression() {
        Expression::Identifier(id) => Some(id.name.as_str().into()),
        Expression::ThisExpression(_) => Some("this".into()),
        Expression::StaticMemberExpression(m) => {
            let property = m.property.name.as_str();
            Some(written(&m.object).map_or_else(|| property.into(), |object| format!("{object}.{property}")))
        }
        Expression::CallExpression(c) => written(&c.callee).map(|callee| format!("{}()", last_two(&callee))),
        _ => None,
    }
}

/// A long chain is named by its end.
fn last_two(callee: &str) -> &str {
    callee.rmatch_indices('.').nth(1).map_or(callee, |(i, _)| &callee[i + 1..])
}

impl Labels {
    fn within(&self, place: &str) -> String {
        self.scope.last().map_or_else(|| place.into(), |outer| format!("{outer} › {place}"))
    }

    fn hint(&mut self, expr: &Expression, hint: Hint) {
        if let Some(start) = function_start(expr) {
            self.hints.insert(start, hint);
        }
    }

    fn returned(&mut self, expr: &Expression) {
        if let Some(outer) = self.scope.last() {
            let label = format!("{outer}()");
            self.hint(expr, Hint::Own(label));
        }
    }

    fn arguments(&mut self, callee: Option<String>, arguments: &[Argument]) {
        let callee = callee.as_deref().map_or("call", last_two);
        for argument in arguments.iter().filter_map(Argument::as_expression) {
            self.hint(argument, Hint::Within(format!("{callee}(ƒ)")));
        }
    }

    fn enter(&mut self, start: u32, id: Option<&str>, kind: &str) -> String {
        let label = match (id, self.hints.remove(&start)) {
            (Some(id), _) => id.into(),
            (None, Some(Hint::Own(label))) => label,
            (None, Some(Hint::Within(place))) => self.within(&place),
            (None, None) => self.within(kind),
        };
        self.out.push(label.clone());
        self.scope.push(label.clone());
        label
    }
}

impl<'a> Visit<'a> for Labels {
    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        self.enter(it.span.start, it.id.as_ref().map(|id| id.name.as_str()), "function");
        walk::walk_function(self, it, flags);
        self.scope.pop();
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        self.enter(it.span.start, None, "arrow");
        if let Some(body) = it.body.as_expression() {
            self.returned(body);
        }
        walk::walk_arrow_function_expression(self, it);
        self.scope.pop();
    }

    fn visit_return_statement(&mut self, it: &ReturnStatement<'a>) {
        if let Some(argument) = &it.argument {
            self.returned(argument);
        }
        walk::walk_return_statement(self, it);
    }

    /// A function takes the binding's name. Anything else puts that name before the functions inside it.
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        let name = match &it.id {
            BindingPattern::BindingIdentifier(id) => Some(id.name.as_str()),
            _ => None,
        };
        let (Some(name), Some(init)) = (name, &it.init) else { return walk::walk_variable_declarator(self, it) };
        if function_start(init).is_some() {
            self.hint(init, Hint::Own(name.into()));
            walk::walk_variable_declarator(self, it);
        } else {
            self.scope.push(self.within(name));
            walk::walk_variable_declarator(self, it);
            self.scope.pop();
        }
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if let Some(name) = key_name(&it.key) {
            self.hints.insert(it.value.span.start, Hint::Own(name));
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_property_definition(&mut self, it: &PropertyDefinition<'a>) {
        if let (Some(name), Some(value)) = (key_name(&it.key), &it.value) {
            self.hint(value, Hint::Own(name));
        }
        walk::walk_property_definition(self, it);
    }

    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        if let Some(name) = key_name(&it.key) {
            self.hint(&it.value, Hint::Own(name));
        }
        walk::walk_object_property(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        let target = match &it.left {
            AssignmentTarget::AssignmentTargetIdentifier(id) => Some(id.name.as_str().to_string()),
            AssignmentTarget::StaticMemberExpression(m) => {
                let property = m.property.name.as_str();
                Some(written(&m.object).map_or_else(|| property.into(), |object| format!("{object}.{property}")))
            }
            _ => None,
        };
        if let Some(target) = target {
            self.hint(&it.right, Hint::Within(target));
        }
        walk::walk_assignment_expression(self, it);
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if let JSXAttributeName::Identifier(name) = &it.name
            && let Some(JSXAttributeValue::ExpressionContainer(c)) = &it.value
            && let Some(value) = c.expression.as_expression()
        {
            self.hint(value, Hint::Within(name.name.as_str().into()));
        }
        walk::walk_jsx_attribute(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if function_start(&it.callee).is_some() {
            self.hint(&it.callee, Hint::Within("IIFE".into()));
        }
        self.arguments(written(&it.callee), &it.arguments);
        walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        let callee = written(&it.callee).map(|c| format!("new {c}"));
        self.arguments(callee, &it.arguments);
        walk::walk_new_expression(self, it);
    }

    fn visit_export_default_declaration(&mut self, it: &ExportDefaultDeclaration<'a>) {
        if let Some(value) = it.declaration.as_expression() {
            self.hint(value, Hint::Own("default export".into()));
        }
        walk::walk_export_default_declaration(self, it);
    }
}

#[cfg(test)]
mod tests;
