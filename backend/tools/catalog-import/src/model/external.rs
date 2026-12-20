//! Formulas that read other workbooks: the cached values Excel stored for
//! single external cells are written into the formula text.

use crate::xlsx::{ExternalValue, Workbook};

/// `[7]Sheet` -> (7, "Sheet").
fn split_book(s: &str) -> Option<(usize, &str)> {
    let tail = s.strip_prefix('[')?;
    let (n, sheet) = tail.split_once(']')?;
    Some((n.parse().ok()?, sheet))
}

/// The cached value of the single external cell at the start of `s` (after
/// the `!`) as formula text, and the number of bytes the address took.
fn external_literal(wb: &Workbook, book: usize, sheet: &str, s: &str) -> Option<(String, usize)> {
    let end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '$'))
        .unwrap_or(s.len());
    if s[end..].starts_with(':') {
        return None; // a range cannot be one literal
    }
    let addr = s[..end].replace('$', "");
    xlcalc::addr::parse_a1(&addr)?;
    let text = literal_text(wb.external_value(book, sheet, &addr)?)?;
    Some((text, end))
}

/// A cached external value as formula text; `None` for an error or a number
/// that is not finite.
fn literal_text(value: &ExternalValue) -> Option<String> {
    Some(match value {
        ExternalValue::Number(raw) => {
            let n = raw.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
            if n < 0.0 {
                format!("({n})")
            } else {
                n.to_string()
            }
        }
        ExternalValue::Text(t) => format!("\"{}\"", t.replace('"', "\"\"")),
        ExternalValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        ExternalValue::Error(_) => return None,
    })
}

/// `formula` with every external single-cell reference replaced by the value
/// Excel cached for it, or `None` if some external reference is a range, has
/// no cached value or an error.
fn inline_external(wb: &Workbook, formula: &str) -> Option<String> {
    let mut out = String::with_capacity(formula.len());
    let mut rest = formula;
    while let Some(c) = rest.chars().next() {
        let used = match c {
            '"' => copy_quoted(rest, '"', &mut out)?,
            '\'' => quoted_book(wb, rest, &mut out)?,
            '[' => bare_book(wb, rest, &mut out)?,
            c => {
                out.push(c);
                c.len_utf8()
            }
        };
        rest = &rest[used..];
    }
    Some(out)
}

/// Copies the quoted run at the start of `rest`; returns its length.
fn copy_quoted(rest: &str, quote: char, out: &mut String) -> Option<usize> {
    let n = xlcalc::quoted_len(rest, quote)?;
    out.push_str(&rest[..n]);
    Some(n)
}

/// A `'...'` run: an external `'[7]Sheet'!A1` becomes its cached value, any
/// other quoted name is copied. Returns the bytes used.
fn quoted_book(wb: &Workbook, rest: &str, out: &mut String) -> Option<usize> {
    let n = xlcalc::quoted_len(rest, '\'')?;
    let after = &rest[n..];
    let name = rest[1..n - 1].replace("''", "'");
    match split_book(&name) {
        Some((book, sheet)) if after.starts_with('!') => {
            let (lit, used) = external_literal(wb, book, sheet, &after[1..])?;
            out.push_str(&lit);
            Some(n + 1 + used)
        }
        _ => copy_quoted(rest, '\'', out),
    }
}

/// An unquoted `[7]Sheet!A1` becomes its cached value. Returns the bytes used.
fn bare_book(wb: &Workbook, rest: &str, out: &mut String) -> Option<usize> {
    let bang = rest.find('!')?;
    let (book, sheet) = split_book(&rest[..bang])?;
    let (lit, used) = external_literal(wb, book, sheet, &rest[bang + 1..])?;
    out.push_str(&lit);
    Some(bang + 1 + used)
}

/// The formula with its external cells inlined, when that leaves a formula
/// that still reads this workbook; `None` means the cell is its cached value.
/// A shifted shared-formula child (`delta != (0, 0)`) is never inlined.
pub(super) fn inlined(wb: &Workbook, formula: &str, delta: (i64, i64)) -> Option<String> {
    if delta != (0, 0) {
        return None;
    }
    inline_external(wb, formula).filter(|f| xlcalc::has_references(f).unwrap_or(false))
}
