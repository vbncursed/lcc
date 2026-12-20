use super::lexer::{Tok, Token};
use crate::addr;
use crate::ast::{
    Axis, BinOp, CellRefExpr, Corner, ExcelError, Expr, Func, RangeExpr, RangeKind, UnOp,
};
use crate::error::{ParseError, syntax};

const MAX_DEPTH: usize = 200;

/// Binary operator levels, loosest first; above them come `%`, unary, atoms.
const LEVELS: usize = 5;

/// Binary operators by level and token.
static BINOPS: [(usize, Tok, BinOp); 12] = [
    (0, Tok::Eq, BinOp::Eq),
    (0, Tok::Ne, BinOp::Ne),
    (0, Tok::Lt, BinOp::Lt),
    (0, Tok::Gt, BinOp::Gt),
    (0, Tok::Le, BinOp::Le),
    (0, Tok::Ge, BinOp::Ge),
    (1, Tok::Amp, BinOp::Concat),
    (2, Tok::Plus, BinOp::Add),
    (2, Tok::Minus, BinOp::Sub),
    (3, Tok::Star, BinOp::Mul),
    (3, Tok::Slash, BinOp::Div),
    (4, Tok::Caret, BinOp::Pow),
];

fn binop(level: usize, tok: &Tok) -> Option<BinOp> {
    BINOPS
        .iter()
        .find(|(l, t, _)| *l == level && t == tok)
        .map(|&(_, _, op)| op)
}

/// `TRUE` / `FALSE` in any case.
fn bool_literal(w: &str) -> Option<bool> {
    if w.eq_ignore_ascii_case("TRUE") {
        Some(true)
    } else if w.eq_ignore_ascii_case("FALSE") {
        Some(false)
    } else {
        None
    }
}

/// One end of a (possible) range.
enum Part {
    Cell(Corner),
    Col(Axis),
    Row(Axis),
}

pub(super) struct Parser {
    toks: Vec<Token>,
    i: usize,
    depth: usize,
}

impl Parser {
    pub(super) fn new(mut toks: Vec<Token>) -> Self {
        // The lexer ends every stream with `Eof`; the indexing below relies on it.
        if toks.last().is_none_or(|t| t.tok != Tok::Eof) {
            let pos = toks.last().map_or(0, |t| t.pos);
            toks.push(Token { tok: Tok::Eof, pos });
        }
        Self {
            toks,
            i: 0,
            depth: 0,
        }
    }

    pub(super) fn parse_formula(mut self) -> Result<Expr, ParseError> {
        let e = self.expr()?;
        match self.peek() {
            Tok::Eof => Ok(e),
            _ => Err(syntax(self.pos(), "unexpected trailing input")),
        }
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.i].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        let last = self.toks.len() - 1;
        &self.toks[(self.i + n).min(last)].tok
    }

    fn pos(&self) -> usize {
        self.toks[self.i].pos
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.i].clone();
        if self.i + 1 < self.toks.len() {
            self.i += 1;
        }
        t
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(syntax(self.pos(), "formula nested too deeply"));
        }
        Ok(())
    }

    fn expr(&mut self) -> Result<Expr, ParseError> {
        self.enter()?;
        let e = self.binary(0);
        self.depth -= 1;
        e
    }

    /// Left-associative precedence climbing (Excel's `^` is left-associative too).
    fn binary(&mut self, level: usize) -> Result<Expr, ParseError> {
        if level == LEVELS {
            return self.percent();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(op) = binop(level, self.peek()) {
            self.bump();
            let right = self.binary(level + 1)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn percent(&mut self) -> Result<Expr, ParseError> {
        let mut e = self.unary()?;
        while *self.peek() == Tok::Percent {
            self.bump();
            e = Expr::Percent(Box::new(e));
        }
        Ok(e)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::Plus => UnOp::Plus,
            _ => return self.primary(),
        };
        self.bump();
        self.enter()?;
        let inner = self.unary();
        self.depth -= 1;
        Ok(Expr::Unary(op, Box::new(inner?)))
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        let pos = self.pos();
        if self.is_3d_reference() {
            return Err(syntax(pos, "3D references are not supported"));
        }
        if self.is_row_range() {
            return self.reference(None);
        }
        if let Some(e) = self.literal() {
            return Ok(e);
        }
        match self.peek().clone() {
            Tok::LParen => self.parenthesized(),
            Tok::QuotedSheet(name) => {
                self.bump();
                self.qualified(name, pos)
            }
            Tok::Word(w) => self.word(w, pos),
            Tok::Eof => Err(syntax(pos, "unexpected end of formula")),
            _ => Err(syntax(pos, "unexpected token")),
        }
    }

    fn parenthesized(&mut self) -> Result<Expr, ParseError> {
        self.bump();
        let e = self.expr()?;
        self.expect_rparen()?;
        Ok(e)
    }

    /// A whole-row range such as `1:3`: digits before a `:`.
    fn is_row_range(&self) -> bool {
        matches!(self.peek(), Tok::Num { raw, .. } if raw.bytes().all(|b| b.is_ascii_digit()))
            && *self.peek_at(1) == Tok::Colon
    }

    /// Consumes a number, text or error literal if one is current.
    fn literal(&mut self) -> Option<Expr> {
        let e = match self.peek() {
            Tok::Num { value, .. } => Expr::Number(*value),
            Tok::Str(s) => Expr::Text(s.clone()),
            Tok::Err(e) => Expr::Error(*e),
            _ => return None,
        };
        self.bump();
        Some(e)
    }

    /// A word: a sheet name before `!`, a function name before `(`, a
    /// boolean literal or a cell reference.
    fn word(&mut self, w: String, pos: usize) -> Result<Expr, ParseError> {
        match (self.peek_at(1), bool_literal(&w)) {
            (Tok::Bang, _) => {
                self.bump();
                self.qualified(w, pos)
            }
            // `TRUE()` and `FALSE()` are the literals, written as functions.
            (Tok::LParen, Some(b)) if *self.peek_at(2) == Tok::RParen => {
                for _ in 0..3 {
                    self.bump();
                }
                Ok(Expr::Bool(b))
            }
            (Tok::LParen, _) => {
                self.bump();
                self.call(&w)
            }
            (_, Some(b)) => {
                self.bump();
                Ok(Expr::Bool(b))
            }
            _ => self.reference(None),
        }
    }

    /// `Sheet1:Sheet3!` prefix at the current position.
    fn is_3d_reference(&self) -> bool {
        let is_sheet = |t: &Tok| matches!(t, Tok::Word(_) | Tok::QuotedSheet(_));
        is_sheet(self.peek())
            && *self.peek_at(1) == Tok::Colon
            && is_sheet(self.peek_at(2))
            && *self.peek_at(3) == Tok::Bang
    }

    fn expect_rparen(&mut self) -> Result<(), ParseError> {
        if *self.peek() == Tok::RParen {
            self.bump();
            Ok(())
        } else {
            Err(syntax(self.pos(), "expected `)`"))
        }
    }

    /// After `Sheet` was consumed: expects `!` and a reference.
    fn qualified(&mut self, sheet: String, pos: usize) -> Result<Expr, ParseError> {
        if sheet.is_empty() {
            return Err(syntax(pos, "empty sheet name"));
        }
        if *self.peek() != Tok::Bang {
            return Err(syntax(self.pos(), "expected `!` after sheet name"));
        }
        self.bump();
        // Excel writes deleted references as `Sheet1!#REF!`.
        if *self.peek() == Tok::Err(ExcelError::Ref) {
            self.bump();
            return Ok(Expr::Error(ExcelError::Ref));
        }
        self.reference(Some(sheet))
    }

    /// After the name was consumed, the `(` is current.
    fn call(&mut self, name: &str) -> Result<Expr, ParseError> {
        let func = Func::from_name(name)
            .ok_or_else(|| ParseError::UnsupportedFunction(name.to_owned()))?;
        self.bump();
        let mut args = Vec::new();
        loop {
            if matches!(self.peek(), Tok::Comma | Tok::RParen) {
                return Err(syntax(self.pos(), "empty argument"));
            }
            args.push(self.expr()?);
            match self.peek() {
                Tok::Comma => {
                    self.bump();
                }
                _ => break,
            }
        }
        self.expect_rparen()?;
        Ok(Expr::Call(func, args))
    }

    fn reference(&mut self, sheet: Option<String>) -> Result<Expr, ParseError> {
        let first = self.part()?;
        if *self.peek() != Tok::Colon {
            return match first {
                (Part::Cell(c), _) => Ok(Expr::Ref(CellRefExpr {
                    sheet,
                    col: c.col,
                    row: c.row,
                    col_abs: c.col_abs,
                    row_abs: c.row_abs,
                })),
                (_, pos) => Err(syntax(pos, "unknown identifier")),
            };
        }
        self.bump();
        let (second, pos2) = self.part()?;
        let kind = match (first.0, second) {
            (Part::Cell(from), Part::Cell(to)) => RangeKind::Cells { from, to },
            (Part::Col(from), Part::Col(to)) => RangeKind::Columns { from, to },
            (Part::Row(from), Part::Row(to)) => RangeKind::Rows { from, to },
            _ => return Err(syntax(pos2, "mismatched range ends")),
        };
        Ok(Expr::Range(RangeExpr { sheet, kind }))
    }

    fn part(&mut self) -> Result<(Part, usize), ParseError> {
        let Token { tok, pos } = self.bump();
        let text = match &tok {
            Tok::Word(w) => w.as_str(),
            Tok::Num { raw, .. } if raw.bytes().all(|b| b.is_ascii_digit()) => raw.as_str(),
            _ => return Err(syntax(pos, "expected a cell reference")),
        };
        let part = addr::parse_cell(text)
            .map(Part::Cell)
            .or_else(|| addr::parse_col_part(text).map(Part::Col))
            .or_else(|| addr::parse_row_part(text).map(Part::Row));
        part.map(|p| (p, pos))
            .ok_or_else(|| syntax(pos, format!("unknown identifier `{text}`")))
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    #[test]
    fn every_binary_operator_is_parsed_from_exactly_one_token() {
        let mut seen = [0_u8; crate::tests::BINOP_COUNT];
        for (level, tok, op) in &BINOPS {
            seen[crate::tests::binop_ordinal(*op)] += 1;
            assert_eq!(binop(*level, tok), Some(*op));
        }
        assert_eq!(seen, [1; crate::tests::BINOP_COUNT]);
    }
}
