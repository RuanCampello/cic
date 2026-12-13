//! Optimisation of the syntax tree, in place and after desugaring
//!
//! A single pass in declaration order replaces what is already known at compile time:
//!
//! - variables that are never assigned become their constant
//! - operations between constants become their result
//! - calls to pure functions with constant arguments are run by the interpreter
//! - `if` and `while` with a constant condition lose the code that never runs
//!
//! At the end, the functions nobody calls any more are removed

use crate::{
    frontend::parser::{
        BinaryOperator, Body, Command, CommandKind, Expression, ExpressionKind, Function, Item,
        Program,
    },
    interpreter::{self, Interpreter},
};
use std::{
    collections::{HashMap, HashSet},
    mem,
};

struct Optimiser<'p, 'i> {
    /// knows only the pure functions seen so far
    interpreter: Interpreter<'p, 'i>,
    globals: HashMap<&'i str, i64>,
    /// parameters and locals of the current function, `None` when they aren't constant
    locals: HashMap<&'i str, Option<i64>>,
}

/// Everything a piece of code can do besides computing with constants
enum Effect<'i> {
    Read(&'i str),
    Write(&'i str),
    Call(&'i str),
    Print,
}

/// optimises a [desugared](crate::desugar) program
pub fn rewrite<'i>(program: &mut Program<'i>) {
    let assigned = assigned_names(program);

    let mut optimiser = Optimiser::default();

    for item in &mut program.items {
        match item {
            Item::Var(var) => {
                optimiser.expression(&mut var.value);
                if let Some(value) = constant(&var.value)
                    && !assigned.contains(var.name.kind)
                {
                    optimiser.globals.insert(var.name.kind, value);
                }
            },
            Item::Fn(function) => {
                if optimiser.function(function) {
                    optimiser.interpreter.register(function);
                }
            },
        }
    }
    optimiser.body(&mut program.main);

    let constants = optimiser.globals;
    remove_unused(program, &constants);
}

/// names assigned anywhere or declared more than once, the remaining globals never change
fn assigned_names<'i>(program: &Program<'i>) -> HashSet<&'i str> {
    let mut declared = HashSet::new();
    let mut assigned = HashSet::new();

    for item in &program.items {
        match item {
            Item::Var(var) => {
                if !declared.insert(var.name.kind) {
                    assigned.insert(var.name.kind);
                }
            },
            Item::Fn(function) => {
                body_effects(&function.body, &mut |effect| note_write(&mut assigned, effect));
            },
        }
    }
    body_effects(&program.main, &mut |effect| note_write(&mut assigned, effect));

    assigned
}

#[inline]
fn note_write<'i>(assigned: &mut HashSet<&'i str>, effect: Effect<'i>) {
    if let Effect::Write(name) = effect {
        assigned.insert(name);
    }
}

#[inline]
fn note_call<'i>(called: &mut HashSet<&'i str>, effect: Effect<'i>) {
    if let Effect::Call(name) = effect {
        called.insert(name);
    }
}

/// drops the constant variables and the functions nobody calls. Functions only call
/// themselves or earlier ones, so going backwards every caller comes before its callees
fn remove_unused<'i>(program: &mut Program<'i>, constants: &HashMap<&'i str, i64>) {
    let mut called = HashSet::new();
    body_effects(&program.main, &mut |effect| note_call(&mut called, effect));

    for i in (0..program.items.len()).rev() {
        let used = match &program.items[i] {
            Item::Var(var) => !constants.contains_key(var.name.kind),
            Item::Fn(function) => called.contains(function.name.kind),
        };
        if !used {
            program.items.remove(i);
            continue;
        }

        let mut visit = |effect| note_call(&mut called, effect);
        match &program.items[i] {
            Item::Var(var) => expression_effects(&var.value, &mut visit),
            Item::Fn(function) => {
                for local in &function.locals {
                    expression_effects(&local.value, &mut visit);
                }
                body_effects(&function.body, &mut visit);
            },
        }
    }
}

/// what `left operator right` becomes when at least one of them is constant
fn simplify<'i>(
    left: &mut Expression<'i>,
    operator: BinaryOperator,
    right: &mut Expression<'i>,
) -> Option<ExpressionKind<'i>> {
    use BinaryOperator as B;
    use ExpressionKind::Integer;

    let take = |expr: &mut Expression<'i>| Some(mem::replace(&mut expr.kind, Integer(0)));

    match (&left.kind, operator, &right.kind) {
        (Integer(lhs), _, Integer(rhs)) => {
            interpreter::apply(operator, *lhs, *rhs).ok().map(Integer)
        },
        (Integer(0), B::And, _) => Some(Integer(0)),
        (Integer(lhs), B::Or, _) if *lhs != 0 => Some(Integer(1)),
        (Integer(0), B::Add, _) | (Integer(1), B::Mul, _) => take(right),
        (_, B::Add | B::Sub, Integer(0)) | (_, B::Mul | B::Div, Integer(1)) => take(left),
        _ => None,
    }
}

#[inline]
const fn constant(expr: &Expression<'_>) -> Option<i64> {
    match expr.kind {
        ExpressionKind::Integer(value) => Some(value),
        _ => None,
    }
}

fn body_effects<'i>(body: &Body<'i>, visit: &mut dyn FnMut(Effect<'i>)) {
    commands_effects(&body.commands, visit);
    expression_effects(&body.result, visit);
}

fn commands_effects<'i>(commands: &[Command<'i>], visit: &mut dyn FnMut(Effect<'i>)) {
    for command in commands {
        match &command.kind {
            CommandKind::Assign { name, value } => {
                expression_effects(value, visit);
                visit(Effect::Write(name.kind));
            },
            CommandKind::Print(value) => {
                expression_effects(value, visit);
                visit(Effect::Print);
            },
            CommandKind::If { condition, then, otherwise } => {
                expression_effects(condition, visit);
                commands_effects(then, visit);
                commands_effects(otherwise, visit);
            },
            CommandKind::While { condition, body } => {
                expression_effects(condition, visit);
                commands_effects(body, visit);
            },
            CommandKind::Compound { .. } | CommandKind::For(_) => {
                unreachable!("desugaring rewrites compound assignments and `for`")
            },
        }
    }
}

fn expression_effects<'i>(expr: &Expression<'i>, visit: &mut dyn FnMut(Effect<'i>)) {
    match &expr.kind {
        ExpressionKind::Integer(_) => {},
        ExpressionKind::Variable(name) => visit(Effect::Read(name)),
        ExpressionKind::Binary { left, right, .. } => {
            expression_effects(left, visit);
            expression_effects(right, visit);
        },
        ExpressionKind::Call { name, args } => {
            args.iter().for_each(|arg| expression_effects(arg, visit));
            visit(Effect::Call(name.kind));
        },
        ExpressionKind::Unary { operator, .. } => {
            unreachable!("desugaring rewrites unary `{}`", operator.as_str())
        },
    }
}

impl<'p, 'i> Default for Optimiser<'p, 'i> {
    fn default() -> Self {
        Optimiser {
            interpreter: Interpreter::at_compile_time(),
            globals: HashMap::new(),
            locals: HashMap::new(),
        }
    }
}

impl<'p, 'i> Optimiser<'p, 'i> {
    /// optimises `function` and tells whether it is pure: it only touches its own variables,
    /// prints nothing and calls only itself or other pure functions
    fn function(&mut self, function: &mut Function<'i>) -> bool {
        let name = function.name.kind;
        let mut assigned = HashSet::new();
        body_effects(&function.body, &mut |effect| note_write(&mut assigned, effect));

        self.locals = function.params.iter().map(|param| (param.kind, None)).collect();
        let mut pure = true;

        for local in &mut function.locals {
            self.expression(&mut local.value);
            // checked before the local is declared: in `var y = y + 1` the `y` read is global
            expression_effects(&local.value, &mut |effect| pure &= self.is_pure(name, effect));

            let value = constant(&local.value).filter(|_| !assigned.contains(local.name.kind));
            self.locals.insert(local.name.kind, value);
        }

        self.body(&mut function.body);
        body_effects(&function.body, &mut |effect| pure &= self.is_pure(name, effect));

        self.locals.clear();
        pure
    }

    fn is_pure(&self, function: &str, effect: Effect<'i>) -> bool {
        match effect {
            Effect::Read(name) | Effect::Write(name) => self.locals.contains_key(name),
            Effect::Call(name) => name == function || self.interpreter.knows(name),
            Effect::Print => false,
        }
    }

    fn body(&mut self, body: &mut Body<'i>) {
        self.commands(&mut body.commands);
        self.expression(&mut body.result);
    }

    fn commands(&mut self, commands: &mut Vec<Command<'i>>) {
        let mut i = 0;
        while i < commands.len() {
            match self.command(&mut commands[i]) {
                Some(taken) => {
                    let len = taken.len();
                    commands.splice(i..=i, taken);
                    i += len;
                },
                None => i += 1,
            }
        }
    }

    /// the commands that replace `command` when its condition is constant
    fn command(&mut self, command: &mut Command<'i>) -> Option<Vec<Command<'i>>> {
        match &mut command.kind {
            CommandKind::Assign { value, .. } | CommandKind::Print(value) => self.expression(value),
            CommandKind::If { condition, then, otherwise } => {
                self.expression(condition);
                self.commands(then);
                self.commands(otherwise);

                return constant(condition).map(|value| match value {
                    0 => mem::take(otherwise),
                    _ => mem::take(then),
                });
            },
            CommandKind::While { condition, body } => {
                self.expression(condition);
                self.commands(body);

                if constant(condition) == Some(0) {
                    return Some(Vec::new());
                }
            },
            CommandKind::Compound { .. } | CommandKind::For(_) => {
                unreachable!("desugaring rewrites compound assignments and `for`")
            },
        }

        None
    }

    /// operands first, so a constant goes up the tree as far as it can
    fn expression(&mut self, expr: &mut Expression<'i>) {
        let simplified = match &mut expr.kind {
            ExpressionKind::Integer(_) => None,
            ExpressionKind::Variable(name) => self.value(name).map(ExpressionKind::Integer),
            ExpressionKind::Binary { left, operator, right } => {
                self.expression(left);
                self.expression(right);
                simplify(left, *operator, right)
            },
            ExpressionKind::Call { name, args } => {
                args.iter_mut().for_each(|arg| self.expression(arg));
                let args: Option<Vec<_>> = args.iter().map(constant).collect();
                args.and_then(|args| self.interpreter.call(name.kind, &args))
                    .map(ExpressionKind::Integer)
            },
            ExpressionKind::Unary { operator, .. } => {
                unreachable!("desugaring rewrites unary `{}`", operator.as_str())
            },
        };

        if let Some(kind) = simplified {
            expr.kind = kind;
        }
    }

    /// locals and parameters hide globals of the same name
    fn value(&self, name: &str) -> Option<i64> {
        match self.locals.get(name) {
            Some(local) => *local,
            None => self.globals.get(name).copied(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{desugar, frontend::parser::parse, semantic::analyse};

    #[track_caller]
    fn assert_rewrites(source: &str, optimised: &str) {
        let mut program = parse(source).unwrap();
        analyse(&program).unwrap();
        desugar::rewrite(&mut program);
        rewrite(&mut program);

        let expected = parse(optimised).unwrap();
        assert_eq!(program.tree().to_string(), expected.tree().to_string(), "{source}");
    }

    #[test]
    fn constants_are_folded() {
        let cases = [
            ("2 + 3 * 4", "14"),
            ("7 % 4 != 3", "0"),
            ("x + 0", "x"),
            ("0 + x * 1", "x"),
            ("x / 1 - 0", "x"),
            ("0 && x / 0", "0"),
            ("3 || x / 0", "1"),
            ("x && 0", "x && 0"),
        ];
        for (source, optimised) in cases {
            assert_rewrites(
                &format!("var x = 1;\nmain {{ x = 2; return {source}; }}"),
                &format!("var x = 1;\nmain {{ x = 2; return {optimised}; }}"),
            );
        }
    }

    #[test]
    fn run_time_failures_are_kept() {
        for failing in ["1 / 0", "1 % 0", "9223372036854775807 + 1"] {
            let source = format!("main {{ return {failing}; }}");
            assert_rewrites(&source, &source);
        }

        let call = "fun f(x) { return 1 / x; }\nmain { return f(0); }";
        assert_rewrites(call, call);
    }

    #[test]
    fn variables_never_assigned_are_constants() {
        assert_rewrites(
            "var a = 6;\nvar b = a + 1;\nvar n = 0;\nmain { n = a * b; return n; }",
            "var n = 0;\nmain { n = 42; return n; }",
        );
        assert_rewrites(
            "var x = 2;\nvar x = x * 21;\nmain { return x; }",
            "var x = 2;\nvar x = x * 21;\nmain { return x; }",
        );
    }

    #[test]
    fn locals_hide_constant_globals() {
        assert_rewrites(
            "var n = 0;\nvar y = 5;\nfun f(y) { return y + n; }\nmain { n = 1; return f(y); }",
            "var n = 0;\nfun f(y) { return y + n; }\nmain { n = 1; return f(5); }",
        );
        assert_rewrites(
            "var y = 5;\nfun f() { var y = y + 1; return y; }\nmain { return f(); }",
            "main { return 6; }",
        );
    }

    #[test]
    fn local_initialised_from_a_global_of_the_same_name_is_not_pure() {
        let source =
            "var y = 5;\nfun f() { var y = y + 1; return y; }\nmain { y = 7; return f(); }";
        assert_rewrites(source, source);
    }

    #[test]
    fn dead_code_is_removed() {
        assert_rewrites(
            "var x = 0;\nmain { if 2 > 1 { x = 1; x = 2; } else { x = 3; } while 0 { x = 4; } if 0 { x = 5; } return x; }",
            "var x = 0;\nmain { x = 1; x = 2; return x; }",
        );
    }

    #[test]
    fn pure_calls_are_evaluated() {
        let fib = "fun fib(n) { var r = 1; if n > 1 { r = fib(n - 1) + fib(n - 2); } return r; }";
        assert_rewrites(
            &format!("{fib}\nfun twice(x) {{ return 2 * fib(x); }}\nmain {{ return twice(10); }}"),
            "main { return 178; }",
        );
    }

    #[test]
    fn calls_with_effects_are_kept() {
        let sources = [
            "var n = 0;\nfun f(x) { n = n + x; return x; }\nmain { return f(1) + n; }",
            "fun f(x) { print(x); return x; }\nfun g(x) { return f(x); }\nmain { return g(1); }",
        ];
        for source in sources {
            assert_rewrites(source, source);
        }
    }

    #[test]
    fn endless_calls_are_kept() {
        let sources = [
            "fun f(x) { while 1 { x = x; } return x; }\nmain { return f(1); }",
            "fun f(x) { return f(x); }\nmain { return f(1); }",
        ];
        for source in sources {
            assert_rewrites(source, source);
        }
    }
}
