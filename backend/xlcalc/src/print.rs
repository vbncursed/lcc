//! [`Expr`] -> canonical formula text (no leading `=`, minimal parentheses).

use std::fmt::Write;

use crate::addr::{self, index_to_col};
use crate::ast::{Axis, BinOp, Corner, Expr, RangeKind, UnOp};

// Binding power, loosest first.
const P_CMP: u8 = 1;
const P_CONCAT: u8 = 2;
const P_ADD: u8 = 3;
const P_MUL: u8 = 4;
const P_POW: u8 = 5;
const P_PERCENT: u8 = 6;
const P_UNARY: u8 = 7;
const P_ATOM: u8 = 8;

fn bin_prec(op: BinOp) -> u8 {
    match op {
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => P_CMP,
        BinOp::Concat => P_CONCAT,
        BinOp::Add | BinOp::Sub => P_ADD,
        BinOp::Mul | BinOp::Div => P_MUL,
        BinOp::Pow => P_POW,
    }
}

const BIN_SYMBOLS: [(BinOp, &str); 12] = [
    (BinOp::Add, "+"),
    (BinOp::Sub, "-"),
    (BinOp::Mul, "*"),
    (BinOp::Div, "/"),
    (BinOp::Pow, "^"),
    (BinOp::Concat, "&"),
    (BinOp::Eq, "="),
    (BinOp::Ne, "<>"),
    (BinOp::Lt, "<"),
    (BinOp::Gt, ">"),
    (BinOp::Le, "<="),
    (BinOp::Ge, ">="),
];

fn bin_str(op: BinOp) -> &'static str {
    BIN_SYMBOLS
        .iter()
        .find(|(o, _)| *o == op)
        .map_or("", |(_, s)| s)
}

fn prec(e: &Expr) -> u8 {
    match e {
        Expr::Binary(op, ..) => bin_prec(*op),
        Expr::Percent(_) => P_PERCENT,
        Expr::Unary(..) => P_UNARY,
        // Negative literals (hand-built ASTs) are always parenthesised in context.
        Expr::Number(n) if n.is_sign_negative() => 0,
        _ => P_ATOM,
    }
}

/// Prints a formula that re-parses to an equal AST.
#[must_use]
pub fn to_formula(e: &Expr) -> String {
    let mut out = String::new();
    write_expr(&mut out, e);
    out
}

fn write_child(out: &mut String, e: &Expr, min_prec: u8) {
    if prec(e) >= min_prec {
        write_expr(out, e);
    } else {
        out.push('(');
        write_expr(out, e);
        out.push(')');
    }
}

fn write_expr(out: &mut String, e: &Expr) {
    match e {
        Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) => write_literal(out, e),
        Expr::Ref(r) => {
            write_sheet(out, r.sheet.as_deref());
            write_corner(
                out,
                Corner {
                    col: r.col,
                    row: r.row,
                    col_abs: r.col_abs,
                    row_abs: r.row_abs,
                },
            );
        }
        Expr::Range(r) => {
            write_sheet(out, r.sheet.as_deref());
            write_range_kind(out, &r.kind);
        }
        // `-(5%)` must keep its parentheses: `-5%` parses as `(-5)%`.
        Expr::Unary(op, inner) => {
            out.push(if *op == UnOp::Neg { '-' } else { '+' });
            write_child(out, inner, P_UNARY);
        }
        Expr::Percent(_) | Expr::Binary(..) => write_chain(out, e),
        Expr::Call(f, args) => {
            out.push_str(f.name());
            write_args(out, args);
        }
    }
}

/// A number, text, boolean or error literal.
fn write_literal(out: &mut String, e: &Expr) {
    match e {
        Expr::Number(n) => {
            let _ = write!(out, "{n}");
        }
        Expr::Text(s) => {
            out.push('"');
            out.push_str(&s.replace('"', "\"\""));
            out.push('"');
        }
        Expr::Bool(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
        Expr::Error(err) => out.push_str(err.as_str()),
        _ => {}
    }
}

fn write_range_kind(out: &mut String, kind: &RangeKind) {
    match kind {
        RangeKind::Cells { from, to } => {
            write_corner(out, *from);
            out.push(':');
            write_corner(out, *to);
        }
        RangeKind::Columns { from, to } => {
            write_axis(out, *from, index_to_col);
            out.push(':');
            write_axis(out, *to, index_to_col);
        }
        RangeKind::Rows { from, to } => {
            write_axis(out, *from, |i| i.to_string());
            out.push(':');
            write_axis(out, *to, |i| i.to_string());
        }
    }
}

fn write_args(out: &mut String, args: &[Expr]) {
    out.push('(');
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_expr(out, a);
    }
    out.push(')');
}

/// Minimum precedence a left operand needs to go without parentheses.
/// All binary operators are left-associative, so left-deep chains (up to
/// thousands of terms) are written iteratively along the left spine.
fn left_min(e: &Expr) -> u8 {
    match e {
        Expr::Percent(_) => P_PERCENT,
        Expr::Binary(op, ..) => bin_prec(*op),
        _ => 0,
    }
}

fn write_chain(out: &mut String, e: &Expr) {
    let mut spine = vec![e];
    let mut cur = e;
    while let Expr::Binary(_, l, _) | Expr::Percent(l) = cur {
        spine.push(l);
        cur = l;
    }
    let paren: Vec<bool> = spine
        .iter()
        .enumerate()
        .map(|(k, n)| k > 0 && prec(n) < left_min(spine[k - 1]))
        .collect();
    for &p in paren.iter().skip(1) {
        if p {
            out.push('(');
        }
    }
    if let Some(leaf) = spine.last() {
        write_expr(out, leaf);
    }
    for k in (0..spine.len().saturating_sub(1)).rev() {
        if paren[k + 1] {
            out.push(')');
        }
        match spine[k] {
            Expr::Binary(op, _, r) => {
                out.push_str(bin_str(*op));
                write_child(out, r, bin_prec(*op) + 1);
            }
            _ => out.push('%'),
        }
    }
}

fn write_corner(out: &mut String, c: Corner) {
    if c.col_abs {
        out.push('$');
    }
    out.push_str(&index_to_col(c.col));
    if c.row_abs {
        out.push('$');
    }
    let _ = write!(out, "{}", c.row);
}

fn write_axis(out: &mut String, a: Axis, name: impl Fn(u32) -> String) {
    if a.abs {
        out.push('$');
    }
    out.push_str(&name(a.index));
}

/// Unquoted only for plain identifiers that cannot be mistaken for a cell,
/// a boolean, or a number; everything else is quoted (`'` doubled).
fn needs_quotes(name: &str) -> bool {
    let mut chars = name.chars();
    let plain = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_');
    !plain
        || addr::parse_cell(name).is_some()
        || name.eq_ignore_ascii_case("TRUE")
        || name.eq_ignore_ascii_case("FALSE")
}

fn write_sheet(out: &mut String, sheet: Option<&str>) {
    let Some(name) = sheet else { return };
    if needs_quotes(name) {
        out.push('\'');
        out.push_str(&name.replace('\'', "''"));
        out.push('\'');
    } else {
        out.push_str(name);
    }
    out.push('!');
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn every_binary_operator_has_exactly_one_symbol() {
        let mut seen = [0_u8; crate::tests::BINOP_COUNT];
        for (op, symbol) in BIN_SYMBOLS {
            seen[crate::tests::binop_ordinal(op)] += 1;
            assert_eq!(bin_str(op), symbol);
            assert_ne!(symbol, "");
        }
        assert_eq!(seen, [1; crate::tests::BINOP_COUNT]);
    }
}
