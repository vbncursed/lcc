//! Evaluator of the subset of Excel formulas used by the cost model.
//!
//! Front end: A1 addresses, the AST, a parser, a canonical printer and
//! relative reference translation. Back end: a value model, a compiler of
//! formulas into flat programs and a lazy, memoised, non-recursive evaluator.

pub mod addr;
pub mod ast;
pub mod error;
pub mod parse;
pub mod print;
pub mod translate;

mod coerce;
mod compile;
mod eval;
mod funcs;
mod index;
mod model;
mod names;
mod value;

#[cfg(test)]
mod tests;

pub use ast::{
    Axis, BinOp, CellRefExpr, Corner, ExcelError, Expr, Func, RangeExpr, RangeKind, UnOp,
};
pub use error::ParseError;
pub use eval::{Diagnostic, Evaluator, Overrides};
pub use model::{Model, ModelBuilder, ModelError, SheetId};
pub use names::{has_references, quoted_len, referenced_sheets, substitute_names};
pub use parse::parse;
pub use print::to_formula;
pub use translate::{delete_row, translate};
pub use value::Value;
