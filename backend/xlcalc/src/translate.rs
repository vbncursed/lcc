//! Shifting relative references, as when a formula is copied to another cell.

use crate::addr::{MAX_COL, MAX_ROW};
use crate::ast::{Axis, BinOp, CellRefExpr, Corner, ExcelError, Expr, RangeExpr, RangeKind};
use crate::error::ParseError;
use crate::model::sheet_key;
use crate::parse::parse;
use crate::print::to_formula;

/// Shifts the relative parts of every reference by `(d_col, d_row)`.
/// A reference that leaves the sheet becomes the `#REF!` literal.
///
/// # Errors
/// Any [`ParseError`] from parsing `formula`.
pub fn translate(formula: &str, d_col: i64, d_row: i64) -> Result<String, ParseError> {
    Ok(to_formula(&map_leaves(&parse(formula)?, &|e| {
        shift_leaf(e, d_col, d_row)
    })))
}

/// Rewrites the references to `row` of the sheet `target` as if that row were
/// deleted: rows below move up, ranges across it shrink, a reference to the
/// row itself becomes `#REF!`. Unqualified references belong to `own`.
///
/// # Errors
/// Any [`ParseError`] from parsing `formula`.
pub fn delete_row(formula: &str, own: &str, target: &str, row: u32) -> Result<String, ParseError> {
    let target = sheet_key(target);
    let hits = |sheet: &Option<String>| sheet_key(sheet.as_deref().unwrap_or(own)) == target;
    Ok(to_formula(&map_leaves(&parse(formula)?, &|e| match e {
        Expr::Ref(r) if hits(&r.sheet) && r.row >= row => delete_ref(r, row),
        Expr::Range(r) if hits(&r.sheet) => delete_range(r, row),
        other => other.clone(),
    })))
}

/// A reference below the deleted row moves up; one to the row itself is `#REF!`.
fn delete_ref(r: &CellRefExpr, row: u32) -> Expr {
    if r.row == row {
        return Expr::Error(ExcelError::Ref);
    }
    Expr::Ref(CellRefExpr {
        row: r.row - 1,
        ..r.clone()
    })
}

/// A range across the deleted row shrinks; one inside it disappears.
fn delete_range(r: &RangeExpr, row: u32) -> Expr {
    let kind = match &r.kind {
        RangeKind::Cells { from, to } => {
            cut_span(from.row, to.row, row).map(|(a, b)| RangeKind::Cells {
                from: Corner { row: a, ..*from },
                to: Corner { row: b, ..*to },
            })
        }
        RangeKind::Rows { from, to } => {
            cut_span(from.index, to.index, row).map(|(a, b)| RangeKind::Rows {
                from: Axis { index: a, ..*from },
                to: Axis { index: b, ..*to },
            })
        }
        columns @ RangeKind::Columns { .. } => Some(columns.clone()),
    };
    range_or_ref(r, kind)
}

/// The rows `a..=b` (either order) after row `d` is deleted; `None` if only
/// `d` was in them.
/// `r` with its extent replaced by `kind`; `#REF!` when nothing is left of it.
fn range_or_ref(r: &RangeExpr, kind: Option<RangeKind>) -> Expr {
    kind.map_or(Expr::Error(ExcelError::Ref), |kind| {
        Expr::Range(RangeExpr {
            sheet: r.sheet.clone(),
            kind,
        })
    })
}

fn cut_span(a: u32, b: u32, d: u32) -> Option<(u32, u32)> {
    let (lo, hi) = (a.min(b), a.max(b));
    let (lo, hi) = (
        if lo > d { lo - 1 } else { lo },
        if hi >= d { hi - 1 } else { hi },
    );
    (lo <= hi && hi >= 1).then_some(if a <= b { (lo, hi) } else { (hi, lo) })
}

fn shift_index(index: u32, abs: bool, delta: i64, max: u32) -> Option<u32> {
    if abs {
        return Some(index);
    }
    let v = i64::from(index).checked_add(delta)?;
    u32::try_from(v).ok().filter(|v| (1..=max).contains(v))
}

fn shift_axis(a: Axis, delta: i64, max: u32) -> Option<Axis> {
    Some(Axis {
        index: shift_index(a.index, a.abs, delta, max)?,
        abs: a.abs,
    })
}

fn shift_corner(c: Corner, dc: i64, dr: i64) -> Option<Corner> {
    Some(Corner {
        col: shift_index(c.col, c.col_abs, dc, MAX_COL)?,
        row: shift_index(c.row, c.row_abs, dr, MAX_ROW)?,
        ..c
    })
}

fn shift_kind(kind: &RangeKind, dc: i64, dr: i64) -> Option<RangeKind> {
    Some(match *kind {
        RangeKind::Cells { from, to } => RangeKind::Cells {
            from: shift_corner(from, dc, dr)?,
            to: shift_corner(to, dc, dr)?,
        },
        RangeKind::Columns { from, to } => RangeKind::Columns {
            from: shift_axis(from, dc, MAX_COL)?,
            to: shift_axis(to, dc, MAX_COL)?,
        },
        RangeKind::Rows { from, to } => RangeKind::Rows {
            from: shift_axis(from, dr, MAX_ROW)?,
            to: shift_axis(to, dr, MAX_ROW)?,
        },
    })
}

/// Pending operator of a left-deep chain, applied after its left operand.
enum Frame {
    Binary(BinOp, Expr),
    Percent,
}

/// Rebuilds `root` with every reference (a leaf) replaced by `f(leaf)`. Left
/// spines are unwound iteratively so long flat chains cannot overflow.
fn map_leaves(root: &Expr, f: &dyn Fn(&Expr) -> Expr) -> Expr {
    let mut frames = Vec::new();
    let mut cur = root;
    let mut acc = loop {
        match cur {
            Expr::Binary(op, l, r) => {
                frames.push(Frame::Binary(*op, map_leaves(r, f)));
                cur = l;
            }
            Expr::Percent(inner) => {
                frames.push(Frame::Percent);
                cur = inner;
            }
            Expr::Unary(op, inner) => break Expr::Unary(*op, Box::new(map_leaves(inner, f))),
            Expr::Call(func, args) => {
                break Expr::Call(*func, args.iter().map(|a| map_leaves(a, f)).collect());
            }
            leaf => break f(leaf),
        }
    };
    while let Some(fr) = frames.pop() {
        acc = match fr {
            Frame::Binary(op, r) => Expr::Binary(op, Box::new(acc), Box::new(r)),
            Frame::Percent => Expr::Percent(Box::new(acc)),
        };
    }
    acc
}

fn shift_leaf(e: &Expr, dc: i64, dr: i64) -> Expr {
    match e {
        Expr::Ref(r) => {
            let c = Corner {
                col: r.col,
                row: r.row,
                col_abs: r.col_abs,
                row_abs: r.row_abs,
            };
            shift_corner(c, dc, dr).map_or(Expr::Error(ExcelError::Ref), |c| {
                Expr::Ref(CellRefExpr {
                    sheet: r.sheet.clone(),
                    col: c.col,
                    row: c.row,
                    ..*r
                })
            })
        }
        Expr::Range(r) => range_or_ref(r, shift_kind(&r.kind, dc, dr)),
        other => other.clone(),
    }
}
