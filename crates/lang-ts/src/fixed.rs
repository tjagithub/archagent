//! Whether an initializer is the same on every run: literals, and operators and containers of them.

use oxc_ast::ast::{ArrayExpressionElement, Expression, ObjectPropertyKind};

/// Built-ins that only wrap the value they are given.
const WRAPPERS: &[&str] = &["Map", "RegExp", "Set", "URL"];

/// `known` tells whether a bare name in this file is itself fixed.
pub(crate) fn fixed(expr: &Expression, known: &dyn Fn(&str) -> bool) -> bool {
    let all = |e: &Expression| fixed(e, known);
    match expr.get_inner_expression() {
        Expression::BooleanLiteral(_)
        | Expression::NullLiteral(_)
        | Expression::NumericLiteral(_)
        | Expression::BigIntLiteral(_)
        | Expression::RegExpLiteral(_)
        | Expression::StringLiteral(_) => true,
        Expression::Identifier(id) => matches!(id.name.as_str(), "undefined" | "NaN" | "Infinity") || known(&id.name),
        Expression::TemplateLiteral(t) => t.expressions.iter().all(all),
        Expression::UnaryExpression(u) => all(&u.argument),
        Expression::BinaryExpression(b) => all(&b.left) && all(&b.right),
        Expression::LogicalExpression(l) => all(&l.left) && all(&l.right),
        Expression::ConditionalExpression(c) => all(&c.test) && all(&c.consequent) && all(&c.alternate),
        Expression::StaticMemberExpression(m) => all(&m.object),
        Expression::ComputedMemberExpression(m) => all(&m.object) && all(&m.expression),
        Expression::ArrayExpression(a) => a.elements.iter().all(|e| match e {
            ArrayExpressionElement::SpreadElement(s) => all(&s.argument),
            ArrayExpressionElement::Elision(_) => true,
            _ => e.as_expression().is_some_and(all),
        }),
        Expression::ObjectExpression(o) => o.properties.iter().all(|p| match p {
            ObjectPropertyKind::SpreadProperty(s) => all(&s.argument),
            ObjectPropertyKind::ObjectProperty(p) => all(&p.value) && p.key.as_expression().is_none_or(all),
        }),
        Expression::NewExpression(n) => {
            matches!(&n.callee, Expression::Identifier(id) if WRAPPERS.contains(&id.name.as_str()))
                && n.arguments.iter().all(|a| a.as_expression().is_some_and(all))
        }
        Expression::CallExpression(c) => {
            c.callee.is_specific_member_access("Object", "freeze")
                && c.arguments.iter().all(|a| a.as_expression().is_some_and(all))
        }
        _ => false,
    }
}
