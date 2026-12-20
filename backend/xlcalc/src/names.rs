//! Substitution of defined names by their references, before parsing.

use crate::addr::{col_to_index, is_word_char, is_word_start, parse_cell};
use crate::ast::{ExcelError, Expr};
use crate::error::{ParseError, syntax};
use crate::model::sheet_key;

/// True for `A1`, `$A$1` and for a bare column (`F`, `$F`) beside a `:`.
fn is_reference(word: &str, beside_colon: bool) -> bool {
    parse_cell(word).is_some()
        || (beside_colon && col_to_index(word.strip_prefix('$').unwrap_or(word)).is_some())
}

/// Replaces every bare identifier of `formula` that is a defined name by
/// `lookup(name)`. String literals, quoted and unquoted sheet names, function
/// names (followed by `(`), `TRUE`/`FALSE`, cell, column and row references
/// and error literals are left alone. An identifier `lookup` does not know is
/// kept, so the parser rejects it later.
///
/// # Errors
/// [`ParseError::Syntax`] for an unterminated string or quoted sheet name.
pub fn substitute_names(
    formula: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<String, ParseError> {
    let mut out = String::with_capacity(formula.len());
    let mut i = 0;
    // Last non-blank character copied to `out`.
    let mut last = ' ';
    while let Some(c) = formula[i..].chars().next() {
        let rest = &formula[i..];
        let (len, replacement) =
            chunk(rest, c, last, lookup).ok_or_else(|| syntax(i, "unterminated literal"))?;
        if let Some(text) = replacement {
            out.push_str(&text);
            last = 'a';
        } else {
            out.push_str(&rest[..len]);
            if !c.is_whitespace() {
                last = rest[..len].chars().next_back().unwrap_or(c);
            }
        }
        i += len;
    }
    Ok(out)
}

/// The piece of `rest` (starting with `c`) to handle next: its byte length and
/// the text replacing it (`None` keeps it as written). `None` for an
/// unterminated literal.
fn chunk(
    rest: &str,
    c: char,
    last: char,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<(usize, Option<String>)> {
    if is_word_start(c) {
        let (n, text) = identifier(rest, last, lookup);
        return Some((n, Some(text)));
    }
    Some((verbatim_len(rest, c)?, None))
}

/// Byte length of the literal, number or other character at the start of
/// `rest` that is copied as written; `None` for an unterminated literal.
fn verbatim_len(rest: &str, c: char) -> Option<usize> {
    Some(match c {
        '"' | '\'' => quoted_len(rest, c)?,
        '#' => error_literal_len(rest),
        c if c.is_ascii_digit() => rest
            .find(|c: char| !(c.is_alphanumeric() || c == '.'))
            .unwrap_or(rest.len()),
        c => c.len_utf8(),
    })
}

/// Byte length of the error literal at the start of `rest`, or 1 for a lone `#`.
fn error_literal_len(rest: &str) -> usize {
    ExcelError::ALL
        .iter()
        .map(|e| e.as_str())
        .find(|e| {
            rest.get(..e.len())
                .is_some_and(|h| h.eq_ignore_ascii_case(e))
        })
        .map_or(1, str::len)
}

/// The identifier at the start of `rest` (`last` is the previous non-blank
/// character): its byte length and what to write for it.
fn identifier(rest: &str, last: char, lookup: &dyn Fn(&str) -> Option<String>) -> (usize, String) {
    let n = rest.find(|c: char| !is_word_char(c)).unwrap_or(rest.len());
    let word = &rest[..n];
    let next = rest[n..].trim_start().chars().next();
    let beside_colon = next == Some(':') || last == ':';
    let skip = next == Some('(')
        || next == Some('!')
        || last == '!'
        || word.eq_ignore_ascii_case("TRUE")
        || word.eq_ignore_ascii_case("FALSE")
        || is_reference(word, beside_colon);
    let text = (!skip)
        .then(|| lookup(word))
        .flatten()
        .unwrap_or_else(|| word.to_owned());
    (n, text)
}

/// Byte length of the `q`-quoted literal at the start of `s` (`qq` escapes `q`).
#[must_use]
pub fn quoted_len(s: &str, q: char) -> Option<usize> {
    let mut chars = s.char_indices().skip(1).peekable();
    while let Some((i, c)) = chars.next() {
        if c == q {
            if chars.peek().is_some_and(|&(_, n)| n == q) {
                chars.next();
            } else {
                return Some(i + 1);
            }
        }
    }
    None
}

/// True if `formula` contains a cell or range reference (an expression made
/// of literals and operators only has none).
///
/// # Errors
/// Any [`ParseError`] from parsing `formula`.
pub fn has_references(formula: &str) -> Result<bool, ParseError> {
    let root = crate::parse::parse(formula)?;
    let mut stack = vec![&root];
    while let Some(e) = stack.pop() {
        match e {
            Expr::Ref(_) | Expr::Range(_) => return Ok(true),
            Expr::Unary(_, a) | Expr::Percent(a) => stack.push(a),
            Expr::Binary(_, a, b) => stack.extend([a.as_ref(), b.as_ref()]),
            Expr::Call(_, args) => stack.extend(args.iter()),
            _ => {}
        }
    }
    Ok(false)
}

/// Distinct sheet names (case-insensitively; first spelling kept, in first-seen
/// order) that `formula` refers to explicitly; unqualified references belong to the formula's own
/// sheet and are not listed.
///
/// # Errors
/// Any [`ParseError`] from parsing `formula`.
pub fn referenced_sheets(formula: &str) -> Result<Vec<String>, ParseError> {
    let root = crate::parse::parse(formula)?;
    let mut out: Vec<String> = Vec::new();
    let mut stack = vec![&root];
    while let Some(e) = stack.pop() {
        let sheet = match e {
            Expr::Ref(r) => r.sheet.as_ref(),
            Expr::Range(r) => r.sheet.as_ref(),
            _ => {
                push_children(e, &mut stack);
                None
            }
        };
        if let Some(s) = sheet
            && !out.iter().any(|o| sheet_key(o) == sheet_key(s))
        {
            out.push(s.clone());
        }
    }
    Ok(out)
}

/// Pushes the operands of `e` so that they pop in source order.
fn push_children<'a>(e: &'a Expr, stack: &mut Vec<&'a Expr>) {
    match e {
        Expr::Unary(_, a) | Expr::Percent(a) => stack.push(a),
        Expr::Binary(_, a, b) => {
            stack.push(b);
            stack.push(a);
        }
        Expr::Call(_, args) => stack.extend(args.iter().rev()),
        _ => {}
    }
}
