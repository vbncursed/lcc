//! `AND` / `OR`.

use super::visit_until_error;
use crate::ast::ExcelError;
use crate::eval::{Evaluator, Item};
use crate::value::Value;

/// Excel rules: ranges contribute numbers and booleans only (text and empty
/// are skipped); a direct text argument is `#VALUE!`; no logical value at all
/// is `#VALUE!`. Every argument is evaluated, the first error (in argument
/// order) wins.
pub(crate) fn logical(args: &[Item], ev: &Evaluator<'_>, is_and: bool) -> Value {
    let mut fold = Fold {
        seen: false,
        acc: is_and,
        is_and,
    };
    for a in args {
        if let Err(e) = fold.item(a, ev) {
            return Value::Error(e);
        }
    }
    if fold.seen {
        Value::Bool(fold.acc)
    } else {
        Value::Error(ExcelError::Value)
    }
}

/// Running `AND` / `OR` over the logical values seen so far.
struct Fold {
    seen: bool,
    acc: bool,
    is_and: bool,
}

impl Fold {
    /// Takes the truth value of a boolean or number; other values are skipped.
    fn push(&mut self, v: &Value) {
        let b = match v {
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            _ => return,
        };
        self.seen = true;
        self.acc = if self.is_and {
            self.acc && b
        } else {
            self.acc || b
        };
    }

    fn item(&mut self, a: &Item, ev: &Evaluator<'_>) -> Result<(), ExcelError> {
        match a {
            Item::V(Value::Text(_)) => Err(ExcelError::Value),
            Item::V(Value::Error(e)) => Err(*e),
            Item::V(v) => {
                self.push(v);
                Ok(())
            }
            Item::Range(r) => visit_until_error(ev, *r, |v| self.push(v)),
        }
    }
}
