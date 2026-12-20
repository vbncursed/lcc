//! The expression walk of the compiler: literals, operators and calls.

use super::{Ctx, Op, Task, arity, takes_refs};
use crate::ast::{Expr, Func, UnOp};
use crate::error::ParseError;
use crate::value::Value;

/// The constant a literal expression stands for.
fn constant(e: &Expr) -> Option<Value> {
    match e {
        Expr::Number(n) => Some(Value::Number(*n)),
        Expr::Text(s) => Some(Value::Text(s.clone())),
        Expr::Bool(b) => Some(Value::Bool(*b)),
        Expr::Error(x) => Some(Value::Error(*x)),
        _ => None,
    }
}

/// Schedules an operator after its operands (nothing for other expressions).
fn operator<'e>(e: &'e Expr, tasks: &mut Vec<Task<'e>>) {
    match e {
        Expr::Unary(op, a) => {
            tasks.push(Task::Emit(match op {
                UnOp::Neg => Op::Neg,
                UnOp::Plus => Op::Plus,
            }));
            tasks.push(Task::Visit(a, false));
        }
        Expr::Percent(a) => {
            tasks.push(Task::Emit(Op::Pct));
            tasks.push(Task::Visit(a, false));
        }
        Expr::Binary(op, a, b) => {
            tasks.push(Task::Emit(Op::Bin(*op)));
            tasks.push(Task::Visit(b, false));
            tasks.push(Task::Visit(a, false));
        }
        _ => {}
    }
}

pub(super) fn visit<'e>(
    e: &'e Expr,
    as_range: bool,
    cx: &mut Ctx<'_>,
    tasks: &mut Vec<Task<'e>>,
) -> Result<(), ParseError> {
    if let Some(v) = constant(e) {
        cx.ops.push(Op::Const(v));
        return Ok(());
    }
    match e {
        Expr::Ref(c) => cx.cell(c, as_range),
        Expr::Range(r) => cx.range(r),
        Expr::Call(f, args) => call(*f, args, cx, tasks)?,
        _ => operator(e, tasks),
    }
    Ok(())
}

/// Whether a lookup's 4th argument can mean exact match: a missing argument
/// or a literal other than `0`/`FALSE` cannot; anything computed is checked
/// when the formula runs.
fn exact_mode_ok(arg: Option<&Expr>) -> bool {
    match arg {
        None | Some(Expr::Text(_) | Expr::Error(_) | Expr::Bool(true)) => false,
        Some(Expr::Number(n)) => *n == 0.0,
        Some(_) => true,
    }
}

/// Excel coerces a typed `"TRUE"`/`"FALSE"` argument of `IF`/`AND`/`OR`; text
/// that comes from a cell or a computation stays text.
fn logical_arg(e: &Expr, refs: bool) -> Task<'_> {
    let lit = |b| Task::Emit(Op::Const(Value::Bool(b)));
    match e {
        Expr::Text(t) if t.eq_ignore_ascii_case("true") => lit(true),
        Expr::Text(t) if t.eq_ignore_ascii_case("false") => lit(false),
        _ => Task::Visit(e, refs),
    }
}

fn call<'e>(
    f: Func,
    args: &'e [Expr],
    cx: &mut Ctx<'_>,
    tasks: &mut Vec<Task<'e>>,
) -> Result<(), ParseError> {
    let (min, max) = arity(f);
    if args.len() < min || args.len() > max {
        return Err(ParseError::Arity {
            func: f.name(),
            got: args.len(),
        });
    }
    if matches!(f, Func::VLookup | Func::HLookup) && !exact_mode_ok(args.get(3)) {
        cx.bad_lookup = true;
    }
    if let (Func::If, [cond, then, rest @ ..]) = (f, args) {
        let konst = |b| Task::Emit(Op::Const(Value::Bool(b)));
        tasks.push(Task::IfEnd);
        tasks.push(
            rest.first()
                .map_or_else(|| konst(false), |e| Task::Visit(e, false)),
        );
        tasks.push(Task::IfElse);
        tasks.push(Task::Visit(then, false));
        tasks.push(Task::IfBegin);
        tasks.push(logical_arg(cond, false));
        return Ok(());
    }
    tasks.push(Task::Emit(Op::Call {
        func: f,
        argc: args.len(),
    }));
    let refs = takes_refs(f);
    let logical = matches!(f, Func::And | Func::Or);
    tasks.extend(args.iter().rev().map(|a| {
        if logical {
            logical_arg(a, refs)
        } else {
            Task::Visit(a, refs)
        }
    }));
    Ok(())
}
