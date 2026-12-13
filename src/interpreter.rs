use std::collections::HashMap;

use thiserror::Error;

use crate::frontend::{
    lexer::Spanned,
    parser::{
        BinaryOperator, Body, Command, CommandKind, Expression, ExpressionKind, Function, Item,
        Program,
    },
};

pub struct Interpreter<'p, 'src> {
    functions: HashMap<&'src str, &'p Function<'src>>,
    globals: Environment<'src>,
    budget: Budget,
}

/// How much an evaluation may still do before giving up
#[derive(Clone, Copy)]
struct Budget {
    steps: u64,
    /// nested calls, which would otherwise overflow the stack of the compiler :X
    depth: u32,
}

#[derive(Debug, PartialEq, Error)]
pub enum EvalErrorKind {
    #[error("arithmetic overflow")]
    Overflow,
    #[error("division by zero")]
    DivisionByZero,
    #[error("evaluation limit reached")]
    LimitReached,
}

pub type EvalError = Spanned<EvalErrorKind>;
pub type Environment<'src> = HashMap<&'src str, i64>;

/// evaluates a [desugared](crate::desugar) program, operands and arguments right to left,
/// the same order as the generated code
pub fn evaluate<'src>(program: &Program<'src>) -> Result<i64, EvalError> {
    let mut interpreter = Interpreter::new(Budget::MAX);
    let mut locals = Environment::new();

    for item in &program.items {
        match item {
            Item::Var(var) => {
                let value = interpreter.eval(&var.value, &locals)?;
                interpreter.globals.insert(var.name.kind, value);
            },
            Item::Fn(function) => interpreter.register(function),
        }
    }

    interpreter.body(&program.main, &mut locals)
}

/// the value of `lhs operator rhs`, the same the compiled code computes
pub fn apply(operator: BinaryOperator, lhs: i64, rhs: i64) -> Result<i64, EvalErrorKind> {
    use BinaryOperator::*;

    let result = match operator {
        Lt => Some(i64::from(lhs < rhs)),
        Gt => Some(i64::from(lhs > rhs)),
        Eq => Some(i64::from(lhs == rhs)),
        Ne => Some(i64::from(lhs != rhs)),
        And => Some(i64::from(lhs != 0 && rhs != 0)),
        Or => Some(i64::from(lhs != 0 || rhs != 0)),

        Add => lhs.checked_add(rhs),
        Sub => lhs.checked_sub(rhs),
        Mul => lhs.checked_mul(rhs),
        Div | Rem if rhs == 0 => return Err(EvalErrorKind::DivisionByZero),
        Div => lhs.checked_div(rhs),
        Rem => lhs.checked_rem(rhs),
        Le | Ge => unreachable!("desugaring rewrites `{}`", operator.as_str()),
    };

    result.ok_or(EvalErrorKind::Overflow)
}

impl Budget {
    const MAX: Self = Self { steps: u64::MAX, depth: u32::MAX };
    const COMPILE_TIME: Self = Self { steps: 100_000, depth: 128 };
}

impl<'p, 'src> Interpreter<'p, 'src> {
    fn new(budget: Budget) -> Self {
        Self {
            functions: HashMap::new(),
            globals: Environment::new(),
            budget,
        }
    }

    /// an interpreter for [call](Self::call), which only knows the functions registered in it
    pub fn at_compile_time() -> Self {
        Self::new(Budget::COMPILE_TIME)
    }

    pub fn register(&mut self, function: &'p Function<'src>) {
        self.functions.insert(function.name.kind, function);
    }

    #[inline]
    pub fn knows(&self, function: &str) -> bool {
        self.functions.contains_key(function)
    }

    /// the result of calling `name`, or `None` if it isn't registered, fails or takes too long
    pub fn call(&mut self, name: &str, args: &[i64]) -> Option<i64> {
        let function = *self.functions.get(name)?;
        let params = function.params.iter().map(|param| param.kind);

        self.budget = Budget::COMPILE_TIME;
        self.invoke(function, params.zip(args.iter().copied()).collect()).ok()
    }

    /// runs `function`, whose parameters are already in `frame`
    fn invoke(
        &mut self,
        function: &Function<'src>,
        mut frame: Environment<'src>,
    ) -> Result<i64, EvalError> {
        let limit = Spanned::new(EvalErrorKind::LimitReached, function.name.span);
        self.budget.depth = self.budget.depth.checked_sub(1).ok_or(limit)?;

        for local in &function.locals {
            let value = self.eval(&local.value, &frame)?;
            frame.insert(local.name.kind, value);
        }
        let result = self.body(&function.body, &mut frame)?;

        self.budget.depth += 1;
        Ok(result)
    }

    fn body(
        &mut self,
        body: &Body<'src>,
        locals: &mut Environment<'src>,
    ) -> Result<i64, EvalError> {
        self.exec(&body.commands, locals)?;
        self.eval(&body.result, locals)
    }

    fn exec(
        &mut self,
        commands: &[Command<'src>],
        locals: &mut Environment<'src>,
    ) -> Result<(), EvalError> {
        Ok(for command in commands {
            match &command.kind {
                CommandKind::Assign { name, value } => {
                    let value = self.eval(value, locals)?;
                    match locals.get_mut(name.kind) {
                        Some(slot) => *slot = value,
                        None => {
                            self.globals.insert(name.kind, value);
                        },
                    }
                },
                CommandKind::If { then, otherwise, condition } => {
                    match self.eval(condition, locals)? {
                        0 => self.exec(otherwise, locals)?,
                        _ => self.exec(then, locals)?,
                    }
                },
                CommandKind::While { body, condition } => {
                    while self.eval(condition, locals)? != 0 {
                        self.exec(body, locals)?;
                    }
                },
                CommandKind::Print(value) => println!("{}", self.eval(value, locals)?),
                CommandKind::Compound { .. } | CommandKind::For(_) => {
                    unreachable!("desugaring rewrites compound assignments and `for`")
                },
            }
        })
    }

    fn eval(
        &mut self,
        expr: &Expression<'src>,
        locals: &Environment<'src>,
    ) -> Result<i64, EvalError> {
        let limit = Spanned::new(EvalErrorKind::LimitReached, expr.span);
        self.budget.steps = self.budget.steps.checked_sub(1).ok_or(limit)?;

        match &expr.kind {
            ExpressionKind::Integer(int) => Ok(*int),
            ExpressionKind::Variable(name) => Ok(*locals
                .get(name)
                .or_else(|| self.globals.get(name))
                .unwrap_or_else(|| unreachable!("semantic analysis let undeclared `{name}`"))),
            ExpressionKind::Call { name, args } => {
                let function = self.functions[name.kind];
                let mut frame = Environment::new();

                for (param, arg) in function.params.iter().zip(args).rev() {
                    let value = self.eval(arg, locals)?;
                    frame.insert(param.kind, value);
                }

                self.invoke(function, frame)
            },
            ExpressionKind::Binary {
                left,
                operator: operator @ (BinaryOperator::And | BinaryOperator::Or),
                right,
            } => {
                let lhs = self.eval(left, locals)? != 0;
                match (operator, lhs) {
                    (BinaryOperator::And, false) | (BinaryOperator::Or, true) => Ok(lhs.into()),
                    _ => Ok((self.eval(right, locals)? != 0).into()),
                }
            },
            ExpressionKind::Binary { left, operator, right } => {
                let rhs = self.eval(right, locals)?;
                let lhs = self.eval(left, locals)?;

                apply(*operator, lhs, rhs).map_err(|kind| {
                    let span = match kind {
                        EvalErrorKind::DivisionByZero => right.span,
                        _ => expr.span,
                    };
                    Spanned::new(kind, span)
                })
            },
            ExpressionKind::Unary { operator, .. } => {
                unreachable!("desugaring rewrites unary `{}`", operator.as_str())
            },
        }
    }
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "evaluation error at {}: {}", self.span, self.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::parser::parse;
    use crate::semantic::analyse;

    fn run(src: &str) -> Result<i64, EvalError> {
        let mut program = parse(src).unwrap();
        let _ = analyse(&program).unwrap();
        crate::desugar::rewrite(&mut program);
        evaluate(&program)
    }

    #[test]
    fn evaluate_example() {
        assert_eq!(run("main { return ((427 / 7) + (11 * (231 + 5))); }"), Ok(2657))
    }
}
