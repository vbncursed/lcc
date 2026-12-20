//! Formula text -> [`Expr`]. Hand-written lexer plus precedence-climbing parser.
//!
//! Decisions: empty arguments (`SUM(A1,,B1)`, `SUM()`) are syntax errors; cell
//! ranges keep their corners as written; any identifier that is not a function
//! call, `TRUE`/`FALSE` or a cell/column/row reference is a syntax error.

mod lexer;
mod parser;

use crate::ast::Expr;
use crate::error::ParseError;

/// Excel's formula length limit.
const MAX_FORMULA_CHARS: usize = 8192;

/// Parses a formula. One leading `=` and surrounding whitespace are tolerated.
///
/// # Errors
/// [`ParseError::Syntax`] for malformed input, [`ParseError::UnsupportedFunction`]
/// for functions outside the supported set. Input over 8192 characters is a
/// syntax error (bounds AST depth, so recursive walkers cannot overflow).
pub fn parse(formula: &str) -> Result<Expr, ParseError> {
    if formula.chars().count() > MAX_FORMULA_CHARS {
        return Err(ParseError::Syntax {
            pos: 0,
            why: format!("formula longer than {MAX_FORMULA_CHARS} characters"),
        });
    }
    parser::Parser::new(lexer::lex(formula)?).parse_formula()
}
