//! Cell values and their text form.

use std::fmt::Write;

use crate::ast::ExcelError;

/// A worksheet value. Errors are ordinary values, as in Excel.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Text(String),
    Bool(bool),
    Empty,
    Error(ExcelError),
}

impl Value {
    /// Text form used by `&`, `CONCATENATE` and `RIGHT` (Excel "General").
    ///
    /// Numbers: rounded to 15 significant digits, trailing zeros dropped,
    /// `-0` prints as `0`. Fixed notation is used while the decimal exponent
    /// `e` of the first digit satisfies `-5 < e < 15`, so `1E14` is
    /// `100000000000000` and `0.0001` is `0.0001`. Outside that window the
    /// scientific form `d.ddddE+nn` / `E-nn` is used with at least two
    /// exponent digits (`1E+15`, `1.5E-07`, `1E+100`). The window is the one
    /// observed for Excel's General format in a wide column; Excel never
    /// shortens digits to fit a cell width during text conversion. Booleans
    /// are `TRUE`/`FALSE`, errors their literal, `Empty` is `""`.
    #[must_use]
    pub fn to_excel_text(&self) -> String {
        match self {
            Self::Number(n) => number_to_text(*n),
            Self::Text(s) => s.clone(),
            Self::Bool(true) => "TRUE".into(),
            Self::Bool(false) => "FALSE".into(),
            Self::Empty => String::new(),
            Self::Error(e) => e.as_str().into(),
        }
    }
}

/// `{:.14e}` (15 significant digits) of a finite number, rendered on the stack so
/// that rounding never allocates.
pub(crate) struct Sci15 {
    buf: [u8; 40],
    len: usize,
}

impl std::fmt::Write for Sci15 {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = self.len + s.len();
        self.buf
            .get_mut(self.len..end)
            .ok_or(std::fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

impl Sci15 {
    pub(crate) fn of(x: f64) -> Option<Self> {
        let mut b = Self {
            buf: [0; 40],
            len: 0,
        };
        std::fmt::write(&mut b, format_args!("{x:.14e}")).ok()?;
        Some(b)
    }

    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

/// Significant digits (no trailing zeros, at least one digit) and the decimal
/// exponent of the first digit, for a finite non-zero `x`, at 15 digits.
pub(crate) fn digits15(x: f64) -> (Vec<u8>, i32) {
    let s = Sci15::of(x).unwrap_or(Sci15 {
        buf: [0; 40],
        len: 0,
    });
    let s = s.as_str();
    let (mant, exp) = s.split_once('e').unwrap_or((s, "0"));
    let mut digits: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).collect();
    while digits.len() > 1 && digits.last() == Some(&b'0') {
        digits.pop();
    }
    (digits, exp.parse().unwrap_or(0))
}

fn number_to_text(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if !x.is_finite() {
        return ExcelError::Num.as_str().into();
    }
    let (digits, exp) = digits15(x);
    let text = String::from_utf8_lossy(&digits).into_owned();
    let mut out = String::new();
    if x < 0.0 {
        out.push('-');
    }
    let count = i32::try_from(text.len()).unwrap_or(15);
    if (-4..15).contains(&exp) {
        if exp < 0 {
            out.push_str("0.");
            out.extend(std::iter::repeat_n(
                '0',
                usize::try_from(-exp - 1).unwrap_or(0),
            ));
            out.push_str(&text);
        } else if count <= exp + 1 {
            out.push_str(&text);
            out.extend(std::iter::repeat_n(
                '0',
                usize::try_from(exp + 1 - count).unwrap_or(0),
            ));
        } else {
            let split = usize::try_from(exp + 1).unwrap_or(0);
            out.push_str(&text[..split]);
            out.push('.');
            out.push_str(&text[split..]);
        }
    } else {
        out.push_str(&text[..1]);
        if text.len() > 1 {
            out.push('.');
            out.push_str(&text[1..]);
        }
        let _ = write!(out, "E{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    out
}
