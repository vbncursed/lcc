//! Test-only helpers shared by the table tests of this crate.
//!
//! The ordinals are exhaustive `match`es without a wildcard: a new variant does not compile
//! until it is listed here, and then the table tests demand its entries in every table.

use crate::ast::{BinOp, Func};

pub(crate) const FUNC_COUNT: usize = 15;
pub(crate) const BINOP_COUNT: usize = 12;

pub(crate) fn func_ordinal(f: Func) -> usize {
    match f {
        Func::Sum => 0,
        Func::VLookup => 1,
        Func::SumIfs => 2,
        Func::If => 3,
        Func::Or => 4,
        Func::Concatenate => 5,
        Func::HLookup => 6,
        Func::RoundUp => 7,
        Func::Average => 8,
        Func::SumProduct => 9,
        Func::SumIf => 10,
        Func::Abs => 11,
        Func::Round => 12,
        Func::And => 13,
        Func::Right => 14,
    }
}

pub(crate) fn binop_ordinal(op: BinOp) -> usize {
    match op {
        BinOp::Add => 0,
        BinOp::Sub => 1,
        BinOp::Mul => 2,
        BinOp::Div => 3,
        BinOp::Pow => 4,
        BinOp::Concat => 5,
        BinOp::Eq => 6,
        BinOp::Ne => 7,
        BinOp::Lt => 8,
        BinOp::Gt => 9,
        BinOp::Le => 10,
        BinOp::Ge => 11,
    }
}
