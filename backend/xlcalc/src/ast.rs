//! Formula syntax tree.

/// Excel error values that can appear as literals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcelError {
    DivZero,
    Value,
    Na,
    Ref,
    Name,
    Num,
}

impl ExcelError {
    pub(crate) const ALL: [Self; 6] = [
        Self::DivZero,
        Self::Value,
        Self::Na,
        Self::Ref,
        Self::Name,
        Self::Num,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DivZero => "#DIV/0!",
            Self::Value => "#VALUE!",
            Self::Na => "#N/A",
            Self::Ref => "#REF!",
            Self::Name => "#NAME?",
            Self::Num => "#NUM!",
        }
    }

    /// Parses the exact (case-insensitive) literal, e.g. `#N/A`.
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|e| e.as_str().eq_ignore_ascii_case(s))
    }
}

/// The supported worksheet functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Func {
    Sum,
    VLookup,
    SumIfs,
    If,
    Or,
    Concatenate,
    HLookup,
    RoundUp,
    Average,
    SumProduct,
    SumIf,
    Abs,
    Round,
    And,
    Right,
}

impl Func {
    /// Every function with its canonical Excel name.
    const NAMES: [(Self, &'static str); 15] = [
        (Self::Sum, "SUM"),
        (Self::VLookup, "VLOOKUP"),
        (Self::SumIfs, "SUMIFS"),
        (Self::If, "IF"),
        (Self::Or, "OR"),
        (Self::Concatenate, "CONCATENATE"),
        (Self::HLookup, "HLOOKUP"),
        (Self::RoundUp, "ROUNDUP"),
        (Self::Average, "AVERAGE"),
        (Self::SumProduct, "SUMPRODUCT"),
        (Self::SumIf, "SUMIF"),
        (Self::Abs, "ABS"),
        (Self::Round, "ROUND"),
        (Self::And, "AND"),
        (Self::Right, "RIGHT"),
    ];

    /// Case-insensitive lookup by Excel name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::NAMES
            .into_iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(f, _)| f)
    }

    /// Canonical upper-case Excel name.
    #[must_use]
    pub fn name(self) -> &'static str {
        Self::NAMES
            .into_iter()
            .find(|&(f, _)| f == self)
            .map_or("", |(_, n)| n)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Plus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

/// A single cell reference (`$A$1`), optionally sheet-qualified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellRefExpr {
    pub sheet: Option<String>,
    pub col: u32,
    pub row: u32,
    pub col_abs: bool,
    pub row_abs: bool,
}

/// A cell address with absolute flags, used as a range end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Corner {
    pub col: u32,
    pub row: u32,
    pub col_abs: bool,
    pub row_abs: bool,
}

/// A column or row index with its absolute flag (whole-column / whole-row ends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axis {
    pub index: u32,
    pub abs: bool,
}

/// Shape of a range. Cell ranges keep the corners as written (not normalised).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeKind {
    Cells { from: Corner, to: Corner },
    Columns { from: Axis, to: Axis },
    Rows { from: Axis, to: Axis },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeExpr {
    pub sheet: Option<String>,
    pub kind: RangeKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    Text(String),
    Bool(bool),
    Error(ExcelError),
    Ref(CellRefExpr),
    Range(RangeExpr),
    Unary(UnOp, Box<Expr>),
    Percent(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

/// Left-deep chains (`1+1+1+...`) are thousands of nodes deep; dropping them
/// recursively could overflow a small stack, so children are detached into a
/// work list and freed one by one.
impl Drop for Expr {
    fn drop(&mut self) {
        let mut stack = Vec::new();
        take_children(self, &mut stack);
        while let Some(mut e) = stack.pop() {
            take_children(&mut e, &mut stack);
        }
    }
}

fn take_children(e: &mut Expr, out: &mut Vec<Expr>) {
    let leaf = || Expr::Number(0.0);
    match e {
        Expr::Unary(_, a) | Expr::Percent(a) => out.push(std::mem::replace(&mut **a, leaf())),
        Expr::Binary(_, a, b) => {
            out.push(std::mem::replace(&mut **a, leaf()));
            out.push(std::mem::replace(&mut **b, leaf()));
        }
        Expr::Call(_, args) => out.append(args),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_function_has_exactly_one_name_that_reads_back() {
        let mut seen = [0_u8; crate::tests::FUNC_COUNT];
        for (f, name) in Func::NAMES {
            seen[crate::tests::func_ordinal(f)] += 1;
            assert_eq!(Func::from_name(name), Some(f), "{name}");
            assert_eq!(f.name(), name);
        }
        assert_eq!(seen, [1; crate::tests::FUNC_COUNT]);
    }
}
