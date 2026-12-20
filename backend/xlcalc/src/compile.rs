//! Compiles a parsed [`Expr`] into a flat postfix program.
//!
//! The walk uses an explicit task stack, so neither the compiler nor the
//! evaluator recurses in proportion to formula length. `IF` becomes
//! conditional jumps so that only the chosen branch is ever executed.

use crate::ast::{BinOp, CellRefExpr, Expr, Func, RangeExpr, RangeKind};
use crate::error::ParseError;
use crate::model::SheetId;
use crate::value::Value;

mod walk;

use walk::visit;

/// How much of a range is open-ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whole {
    No,
    Columns,
    Rows,
}

/// A normalised rectangle (`c1 <= c2`, `r1 <= r2`) on one sheet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rect {
    pub sheet: SheetId,
    pub c1: u32,
    pub r1: u32,
    pub c2: u32,
    pub r2: u32,
    pub whole: Whole,
}

#[derive(Debug)]
pub(crate) enum Op {
    Const(Value),
    Cell {
        sheet: SheetId,
        col: u32,
        row: u32,
    },
    Range(Rect),
    Neg,
    Plus,
    Pct,
    Bin(BinOp),
    /// Final `+`/`-` of a cell's formula: `Bin` plus the cancellation snap.
    BinFinal(BinOp),
    Call {
        func: Func,
        argc: usize,
    },
    /// Pops the condition; jumps to `else_pc` on FALSE, to `end_pc` (with an
    /// error pushed) on an invalid condition, falls through on TRUE.
    If {
        else_pc: usize,
        end_pc: usize,
    },
    Jump(usize),
}

impl Op {
    fn sheet_mut(&mut self) -> Option<&mut SheetId> {
        match self {
            Self::Cell { sheet, .. } => Some(sheet),
            Self::Range(r) => Some(&mut r.sheet),
            _ => None,
        }
    }
}

/// A compiled formula. `unresolved` lists `(op index, sheet name)` pairs for
/// references to sheets that did not exist at compile time.
pub(crate) struct Compiled {
    pub ops: Vec<Op>,
    pub unresolved: Vec<(usize, String)>,
    /// A VLOOKUP/HLOOKUP whose 4th argument is a literal other than `0`/`FALSE`
    /// (or is missing): only exact match is supported.
    pub bad_lookup: bool,
}

impl Compiled {
    pub(crate) fn patch_sheet(&mut self, op: usize, id: SheetId) {
        if let Some(s) = self.ops.get_mut(op).and_then(Op::sheet_mut) {
            *s = id;
        }
    }
}

enum Task<'e> {
    Visit(&'e Expr, bool),
    Emit(Op),
    IfBegin,
    IfElse,
    IfEnd,
}

/// Functions whose single-cell reference arguments are references (text and
/// empty cells are skipped) rather than values.
fn takes_refs(f: Func) -> bool {
    matches!(
        f,
        Func::Sum | Func::Average | Func::And | Func::Or | Func::SumProduct
    )
}

fn arity(f: Func) -> (usize, usize) {
    match f {
        Func::Sum | Func::Average | Func::And | Func::Or | Func::Concatenate | Func::SumProduct => {
            (1, usize::MAX)
        }
        Func::Abs => (1, 1),
        Func::Round | Func::RoundUp => (2, 2),
        Func::Right => (1, 2),
        Func::VLookup | Func::HLookup => (3, 4),
        Func::If | Func::SumIf => (2, 3),
        Func::SumIfs => (3, usize::MAX),
    }
}

struct Ctx<'a> {
    own: SheetId,
    lookup: &'a dyn Fn(&str) -> Option<SheetId>,
    ops: Vec<Op>,
    unresolved: Vec<(usize, String)>,
    bad_lookup: bool,
}

impl Ctx<'_> {
    fn sheet(&mut self, name: Option<&str>) -> SheetId {
        match name {
            None => self.own,
            Some(n) => (self.lookup)(n).unwrap_or_else(|| {
                self.unresolved.push((self.ops.len(), n.to_string()));
                self.own
            }),
        }
    }

    fn cell(&mut self, c: &CellRefExpr, as_range: bool) {
        let sheet = self.sheet(c.sheet.as_deref());
        self.ops.push(if as_range {
            Op::Range(Rect {
                sheet,
                c1: c.col,
                r1: c.row,
                c2: c.col,
                r2: c.row,
                whole: Whole::No,
            })
        } else {
            Op::Cell {
                sheet,
                col: c.col,
                row: c.row,
            }
        });
    }

    fn range(&mut self, r: &RangeExpr) {
        let sheet = self.sheet(r.sheet.as_deref());
        let (c1, r1, c2, r2, whole) = match &r.kind {
            RangeKind::Cells { from, to } => (from.col, from.row, to.col, to.row, Whole::No),
            RangeKind::Columns { from, to } => (from.index, 1, to.index, u32::MAX, Whole::Columns),
            RangeKind::Rows { from, to } => (1, from.index, u32::MAX, to.index, Whole::Rows),
        };
        self.ops.push(Op::Range(Rect {
            sheet,
            c1: c1.min(c2),
            r1: r1.min(r2),
            c2: c1.max(c2),
            r2: r1.max(r2),
            whole,
        }));
    }
}

/// Compiles `expr` for a formula living on sheet `own`. `lookup` resolves
/// (case-insensitively) the sheets that exist so far.
///
/// # Errors
/// A wrong number of arguments for a function is reported as a syntax error.
pub(crate) fn compile(
    expr: &Expr,
    own: SheetId,
    lookup: &dyn Fn(&str) -> Option<SheetId>,
) -> Result<Compiled, ParseError> {
    let mut cx = Ctx {
        own,
        lookup,
        ops: Vec::new(),
        unresolved: Vec::new(),
        bad_lookup: false,
    };
    let mut tasks = Vec::new();
    match expr {
        // The top-level +/- of a formula gets Excel's cancellation snap.
        Expr::Binary(op @ (BinOp::Add | BinOp::Sub), a, b) => {
            tasks.push(Task::Emit(Op::BinFinal(*op)));
            tasks.push(Task::Visit(b, false));
            tasks.push(Task::Visit(a, false));
        }
        _ => tasks.push(Task::Visit(expr, false)),
    }
    // (index of the If op, index of the Jump op once known)
    let mut patches: Vec<(usize, usize)> = Vec::new();
    while let Some(t) = tasks.pop() {
        match t {
            Task::Emit(op) => cx.ops.push(op),
            Task::IfBegin => {
                patches.push((cx.ops.len(), 0));
                cx.ops.push(Op::If {
                    else_pc: 0,
                    end_pc: 0,
                });
            }
            Task::IfElse => if_else(&mut cx.ops, &mut patches),
            Task::IfEnd => if_end(&mut cx.ops, &mut patches),
            Task::Visit(e, as_range) => visit(e, as_range, &mut cx, &mut tasks)?,
        }
    }
    Ok(Compiled {
        ops: cx.ops,
        unresolved: cx.unresolved,
        bad_lookup: cx.bad_lookup,
    })
}

/// `IF` reached its else branch: jump over it from the then branch, and let
/// the `If` op point at the else branch.
fn if_else(ops: &mut Vec<Op>, patches: &mut [(usize, usize)]) {
    let jump = ops.len();
    ops.push(Op::Jump(0));
    let at = ops.len();
    if let Some(p) = patches.last_mut() {
        p.1 = jump;
        if let Some(Op::If { else_pc, .. }) = ops.get_mut(p.0) {
            *else_pc = at;
        }
    }
}

/// `IF` ended: both the `If` op and the then-branch jump now point past it.
fn if_end(ops: &mut [Op], patches: &mut Vec<(usize, usize)>) {
    let end = ops.len();
    if let Some((i, j)) = patches.pop() {
        if let Some(Op::If { end_pc, .. }) = ops.get_mut(i) {
            *end_pc = end;
        }
        if let Some(Op::Jump(t)) = ops.get_mut(j) {
            *t = end;
        }
    }
}
