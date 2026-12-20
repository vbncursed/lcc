//! `SUMPRODUCT`.

use super::grid::Grid;
use crate::ast::ExcelError;
use crate::coerce::finite;
use crate::eval::{Evaluator, Item};
use crate::value::Value;

/// Sum of element-wise products of equally shaped arrays; non-numeric
/// entries (text, booleans, empty) count as 0, an error entry is the result.
pub(crate) fn sumproduct(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let grids: Vec<Grid> = args.iter().map(Grid::new).collect();
    let Some(first) = grids.first() else {
        return Value::Error(ExcelError::Value);
    };
    if grids.iter().any(|g| !g.same_shape(first)) {
        return Value::Error(ExcelError::Value);
    }
    let w = grids.iter().map(|g| g.w).max().unwrap_or(0);
    let h = grids.iter().map(|g| g.h).max().unwrap_or(0);
    let mut acc = 0.0;
    for j in 0..h {
        for i in 0..w {
            let mut product = 1.0;
            for g in &grids {
                match g.get(ev, i, j) {
                    Value::Number(n) => product *= n,
                    Value::Error(e) => return Value::Error(*e),
                    _ => product = 0.0,
                }
            }
            acc += product;
        }
    }
    finite(acc)
}
