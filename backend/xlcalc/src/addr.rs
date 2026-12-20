//! A1-style addresses.

use crate::ast::{Axis, Corner};

pub const MAX_COL: u32 = 16_384;
pub const MAX_ROW: u32 = 1_048_576;

/// `A` = 1, `Z` = 26, `AA` = 27, up to `XFD` = 16384; case-insensitive.
#[must_use]
pub fn col_to_index(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 || !s.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let n = s.bytes().fold(0u32, |acc, b| {
        acc * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1
    });
    (n <= MAX_COL).then_some(n)
}

/// Inverse of [`col_to_index`]; empty string for 0.
#[must_use]
pub fn index_to_col(mut n: u32) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        // n % 26 < 26, so the narrowing is lossless.
        out.push(b'A' + u8::try_from(n % 26).unwrap_or(0));
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// Parses `A1` / `$A$1` / `$A1` / `A$1` into (column, row).
#[must_use]
pub fn parse_a1(s: &str) -> Option<(u32, u32)> {
    parse_cell(s).map(|c| (c.col, c.row))
}

pub(crate) fn parse_cell(s: &str) -> Option<Corner> {
    let (col_abs, rest) = strip_dollar(s);
    let split = rest.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, rest) = rest.split_at(split);
    let (row_abs, digits) = strip_dollar(rest);
    Some(Corner {
        col: col_to_index(letters)?,
        row: row_number(digits)?,
        col_abs,
        row_abs,
    })
}

/// `F` or `$F` (whole-column range end).
pub(crate) fn parse_col_part(s: &str) -> Option<Axis> {
    let (abs, letters) = strip_dollar(s);
    Some(Axis {
        index: col_to_index(letters)?,
        abs,
    })
}

/// `5` or `$5` (whole-row range end).
pub(crate) fn parse_row_part(s: &str) -> Option<Axis> {
    let (abs, digits) = strip_dollar(s);
    Some(Axis {
        index: row_number(digits)?,
        abs,
    })
}

fn strip_dollar(s: &str) -> (bool, &str) {
    s.strip_prefix('$').map_or((false, s), |r| (true, r))
}

fn row_number(digits: &str) -> Option<u32> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits
        .parse::<u32>()
        .ok()
        .filter(|r| (1..=MAX_ROW).contains(r))
}

/// A character a bare identifier or reference can start with.
pub(crate) fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '_' | '$')
}

/// A character that may be part of a bare identifier or reference.
pub(crate) fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$')
}
