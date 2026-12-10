//! Syntactic transformations that rewrite the sugar of the language into the core
//! constructs the backends know, in place and after semantic analysis

use crate::frontend::{
    lexer::{Span, Spanned},
    parser::{
        BinaryOperator, Body, Command, CommandKind, Expression, ExpressionKind, For, Item, Program,
        UnaryOperator,
    },
};
use std::mem;

/// rewrites every `Unary`, `Compound`, `For`, `<=`, `>=`, `&&` and `||` of `program`
pub fn rewrite(program: &mut Program<'_>) {
    for item in &mut program.items {
        match item {
            Item::Var(var) => expression(&mut var.value),
            Item::Fn(function) => {
                function.locals.iter_mut().for_each(|local| expression(&mut local.value));
                body(&mut function.body);
            },
        }
    }

    body(&mut program.main);
}

fn body(body: &mut Body<'_>) {
    commands(&mut body.commands);
    expression(&mut body.result);
}

fn commands(commands: &mut Vec<Command<'_>>) {
    let mut i = 0;
    while i < commands.len() {
        if let Some(init) = command(&mut commands[i]) {
            commands.insert(i, init);
            i += 1;
        }
        i += 1;
    }
}

/// a `for` becomes a `while` and hands back its initialiser, which goes right before it
fn command<'i>(command: &mut Command<'i>) -> Option<Command<'i>> {
    match &mut command.kind {
        CommandKind::Assign { value, .. } => expression(value),
        CommandKind::Compound { name, operator, value } => {
            expression(value);
            let name = *name;
            let variable = node(ExpressionKind::Variable(name.kind), name.span);
            let right = Box::new(mem::replace(value, hole(value.span)));

            let value = binary(variable, *operator, right);
            command.kind = CommandKind::Assign { name, value: Spanned::new(value, command.span) };
        },
        CommandKind::If { condition, then, otherwise } => {
            expression(condition);
            commands(then);
            commands(otherwise);
        },
        CommandKind::While { condition, body } => {
            expression(condition);
            commands(body);
        },
        CommandKind::For(_) => {
            let placeholder =
                CommandKind::While { condition: hole(command.span), body: Vec::new() };
            let CommandKind::For(boxed) = mem::replace(&mut command.kind, placeholder) else {
                unreachable!("matched a `for` right above");
            };
            let For { mut init, mut condition, step, mut body } = *boxed;

            assert!(self::command(&mut init).is_none(), "a `for` initialiser is an assignment");
            expression(&mut condition);
            body.push(step);
            commands(&mut body);

            command.kind = CommandKind::While { condition, body };
            return Some(init);
        },
    }

    None
}

/// children first, so every operand is already core when its parent is rewritten
fn expression(expr: &mut Expression<'_>) {
    use BinaryOperator as B;
    use ExpressionKind::*;
    use UnaryOperator as U;

    match &mut expr.kind {
        Integer(_) | Variable(_) => return,
        Call { args, .. } => return args.iter_mut().for_each(expression),
        Binary { left, right, .. } => {
            expression(left);
            expression(right);
        },
        Unary { operand, .. } => expression(operand),
    }

    let span = expr.span;
    expr.kind = match mem::replace(&mut expr.kind, Integer(0)) {
        Unary { operator: U::Neg, operand } => binary(integer(0, span), B::Sub, operand),
        Unary { operator: U::Not, operand } => is_zero(operand),
        Binary { left, operator: B::Le, right } => is_zero(node(binary(left, B::Gt, right), span)),
        Binary { left, operator: B::Ge, right } => is_zero(node(binary(left, B::Lt, right), span)),
        Binary { left, operator: B::And, right } => is_zero(node(falsities(left, right), span)),
        Binary { left, operator: B::Or, right } => {
            binary(node(falsities(left, right), span), B::Lt, integer(2, span))
        },
        core => core,
    };
}

/// `(left == 0) + (right == 0)`, how many of the operands are false
fn falsities<'i>(left: Box<Expression<'i>>, right: Box<Expression<'i>>) -> ExpressionKind<'i> {
    let (left_span, right_span) = (left.span, right.span);
    let left = node(is_zero(left), left_span);
    let right = node(is_zero(right), right_span);

    binary(left, BinaryOperator::Add, right)
}

/// `operand == 0`, which is `1` exactly when `operand` is false
fn is_zero(operand: Box<Expression<'_>>) -> ExpressionKind<'_> {
    let span = operand.span;
    binary(operand, BinaryOperator::Eq, integer(0, span))
}

#[inline(always)]
const fn binary<'i>(
    left: Box<Expression<'i>>,
    operator: BinaryOperator,
    right: Box<Expression<'i>>,
) -> ExpressionKind<'i> {
    ExpressionKind::Binary { left, operator, right }
}

#[inline]
fn integer<'i>(value: i64, span: Span) -> Box<Expression<'i>> {
    node(ExpressionKind::Integer(value), span)
}

#[inline]
fn node(kind: ExpressionKind<'_>, span: Span) -> Box<Expression<'_>> {
    Box::new(Spanned::new(kind, span))
}

/// stands in for an expression moved out of the tree until its parent is rebuilt
#[inline]
fn hole<'i>(span: Span) -> Expression<'i> {
    Spanned::new(ExpressionKind::Integer(0), span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{frontend::parser::parse, semantic::analyse};

    #[track_caller]
    fn assert_rewrites(sugared: &str, core: &str) {
        let mut program = parse(sugared).unwrap();
        analyse(&program).unwrap();
        rewrite(&mut program);

        let expected = parse(core).unwrap();
        assert_eq!(program.tree().to_string(), expected.tree().to_string(), "{sugared}");
    }

    #[test]
    fn compound_assignments_become_assignments() {
        let cases = [
            ("x += y * 7;", "x = x + y * 7;"),
            ("x -= y;", "x = x - y;"),
            ("x *= y + 7;", "x = x * (y + 7);"),
            ("x /= 2;", "x = x / 2;"),
            ("x++;", "x = x + 1;"),
            ("x--;", "x = x - 1;"),
        ];
        for (sugared, core) in cases {
            assert_rewrites(
                &format!("var x = 1;\nvar y = 2;\nmain {{ {sugared} return x; }}"),
                &format!("var x = 1;\nvar y = 2;\nmain {{ {core} return x; }}"),
            );
        }
    }

    #[test]
    fn operators_become_core_operators() {
        let cases = [
            ("-x", "0 - x"),
            ("-x * 2", "(0 - x) * 2"),
            ("!x", "x == 0"),
            ("x <= y + 1", "(x > y + 1) == 0"),
            ("x >= y", "(x < y) == 0"),
            ("x && y", "(x == 0) + (y == 0) == 0"),
            ("x || y", "(x == 0) + (y == 0) < 2"),
            ("x || y && !x", "(x == 0) + (((y == 0) + ((x == 0) == 0) == 0) == 0) < 2"),
        ];
        for (sugared, core) in cases {
            assert_rewrites(
                &format!("var x = 1;\nvar y = 2;\nmain {{ return {sugared}; }}"),
                &format!("var x = 1;\nvar y = 2;\nmain {{ return {core}; }}"),
            );
        }
    }

    #[test]
    fn if_without_else_has_an_empty_else() {
        assert_rewrites(
            "var x = 1;\nmain { if x { x = 2; } return x; }",
            "var x = 1;\nmain { if x { x = 2; } else { } return x; }",
        );
    }

    #[test]
    fn declarations_without_initialiser_start_at_zero() {
        assert_rewrites(
            "var x;\nfun f() { var y; return y; }\nmain { return x; }",
            "var x = 0;\nfun f() { var y = 0; return y; }\nmain { return x; }",
        );
    }

    #[test]
    fn for_becomes_its_initialiser_and_a_while() {
        assert_rewrites(
            "var x = 9;\nvar s = 0;\nmain { s = 1; for (x = 0; x < 10; x++) { s += x; } return s; }",
            "var x = 9;\nvar s = 0;\nmain { s = 1; x = 0; while x < 10 { s = s + x; x = x + 1; } return s; }",
        );
    }

    #[test]
    fn nested_sugar_is_rewritten_everywhere() {
        assert_rewrites(
            "var i;\nvar j;\nfun f(n) { var k = -n; for (i = 0; i <= n; i += 1) { for (j = 0; j < i; j++) { k += j; } if !k { k--; } } return k; }\nmain { return f(3); }",
            "var i = 0;\nvar j = 0;\nfun f(n) { var k = 0 - n; i = 0; while (i > n) == 0 { j = 0; while j < i { k = k + j; j = j + 1; } if k == 0 { k = k - 1; } else { } i = i + 1; } return k; }\nmain { return f(3); }",
        );
    }
}
