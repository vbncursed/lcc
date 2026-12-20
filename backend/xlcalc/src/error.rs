use thiserror::Error;

/// Failure to turn formula text into an AST.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseError {
    /// Malformed formula; `pos` is a byte offset into the input.
    #[error("syntax error at byte {pos}: {why}")]
    Syntax { pos: usize, why: String },
    /// A supported function called with a wrong number of arguments. The AST
    /// carries no positions, so this error names the call, not a byte.
    #[error("wrong number of arguments for {func}: {got}")]
    Arity { func: &'static str, got: usize },
    /// A function outside the supported set.
    #[error("unsupported function {0}")]
    UnsupportedFunction(String),
}

/// A [`ParseError::Syntax`] at byte `pos`.
pub(crate) fn syntax(pos: usize, why: impl Into<String>) -> ParseError {
    ParseError::Syntax {
        pos,
        why: why.into(),
    }
}
