use crate::addr::{is_word_char, is_word_start};
use crate::ast::ExcelError;
use crate::error::{ParseError, syntax};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tok {
    /// Numeric literal; `raw` is the source text (to spot `1` in `1:1`).
    Num {
        value: f64,
        raw: String,
    },
    Str(String),
    /// Unquoted word: function name, cell/column/row reference, sheet name, TRUE/FALSE.
    Word(String),
    /// `'quoted sheet name'` (quotes removed, `''` collapsed).
    QuotedSheet(String),
    Err(ExcelError),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Amp,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Percent,
    LParen,
    RParen,
    Comma,
    Colon,
    Bang,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Token {
    pub tok: Tok,
    /// Byte offset in the original input.
    pub pos: usize,
}

pub(super) fn lex(src: &str) -> Result<Vec<Token>, ParseError> {
    let mut lx = Lexer { src, i: 0 };
    lx.skip_ws();
    if lx.peek() == Some('=') {
        lx.i += 1;
    }
    let mut out = Vec::new();
    loop {
        lx.skip_ws();
        let pos = lx.i;
        let Some(c) = lx.peek() else {
            out.push(Token { tok: Tok::Eof, pos });
            return Ok(out);
        };
        let tok = lx.token(c, pos)?;
        out.push(Token { tok, pos });
    }
}

struct Lexer<'a> {
    src: &'a str,
    i: usize,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<char> {
        self.src[self.i..].chars().next()
    }

    fn peek2(&self) -> Option<char> {
        self.src[self.i..].chars().nth(1)
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += self.peek().map_or(0, char::len_utf8);
        }
    }

    fn take_while(&mut self, f: impl Fn(char) -> bool) -> &str {
        let start = self.i;
        while let Some(c) = self.peek().filter(|&c| f(c)) {
            self.i += c.len_utf8();
        }
        &self.src[start..self.i]
    }

    fn token(&mut self, c: char, pos: usize) -> Result<Tok, ParseError> {
        if let Some(t) = single_char(c) {
            self.i += 1;
            return Ok(t);
        }
        match c {
            '<' | '>' => Ok(self.comparison(c)),
            '"' | '\'' | '#' => self.literal(c, pos),
            c if self.starts_number(c) => self.number(pos),
            c if is_word_start(c) => Ok(Tok::Word(self.take_while(is_word_char).to_owned())),
            c => Err(unsupported(c, pos)),
        }
    }

    /// A digit, or a `.` followed by one.
    fn starts_number(&self, c: char) -> bool {
        c.is_ascii_digit() || (c == '.' && self.peek2().is_some_and(|d| d.is_ascii_digit()))
    }

    /// A string, quoted sheet name or error literal, introduced by `c`.
    fn literal(&mut self, c: char, pos: usize) -> Result<Tok, ParseError> {
        match c {
            '"' => self.quoted('"', pos, "unterminated string").map(Tok::Str),
            '\'' => self
                .quoted('\'', pos, "unterminated sheet name")
                .map(Tok::QuotedSheet),
            _ => self.error_literal(pos),
        }
    }

    /// `<`, `<=`, `<>`, `>` or `>=`, starting at `c`.
    fn comparison(&mut self, c: char) -> Tok {
        self.i += 1;
        let tok = match (c, self.peek()) {
            ('<', Some('=')) => Tok::Le,
            ('<', Some('>')) => Tok::Ne,
            ('>', Some('=')) => Tok::Ge,
            ('<', _) => return Tok::Lt,
            _ => return Tok::Gt,
        };
        self.i += 1;
        tok
    }

    /// Reads a `q`-delimited text where `qq` is an escaped `q`.
    fn quoted(&mut self, q: char, pos: usize, unterminated: &str) -> Result<String, ParseError> {
        self.i += 1;
        let mut s = String::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(syntax(pos, unterminated));
            };
            self.i += c.len_utf8();
            if c != q {
                s.push(c);
            } else if self.peek() == Some(q) {
                self.i += 1;
                s.push(q);
            } else {
                return Ok(s);
            }
        }
    }

    fn error_literal(&mut self, pos: usize) -> Result<Tok, ParseError> {
        let rest = &self.src[self.i..];
        for e in ExcelError::ALL {
            let n = e.as_str().len();
            if rest
                .get(..n)
                .is_some_and(|h| h.eq_ignore_ascii_case(e.as_str()))
            {
                self.i += n;
                return Ok(Tok::Err(e));
            }
        }
        Err(syntax(pos, "unknown error literal"))
    }

    fn number(&mut self, pos: usize) -> Result<Tok, ParseError> {
        let digits = |lx: &mut Self| lx.take_while(|c| c.is_ascii_digit()).len();
        digits(self);
        if self.peek() == Some('.') {
            self.i += 1;
            digits(self);
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            let save = self.i;
            self.i += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.i += 1;
            }
            if digits(self) == 0 {
                self.i = save;
            }
        }
        let raw = &self.src[pos..self.i];
        match raw.parse::<f64>() {
            Ok(value) if value.is_finite() => Ok(Tok::Num {
                value,
                raw: raw.to_owned(),
            }),
            _ => Err(syntax(pos, "number out of range")),
        }
    }
}

/// Operators and separators that are one character long.
static SINGLE_CHARS: [(char, Tok); 13] = [
    ('+', Tok::Plus),
    ('-', Tok::Minus),
    ('*', Tok::Star),
    ('/', Tok::Slash),
    ('^', Tok::Caret),
    ('&', Tok::Amp),
    ('=', Tok::Eq),
    ('%', Tok::Percent),
    ('(', Tok::LParen),
    (')', Tok::RParen),
    (',', Tok::Comma),
    (':', Tok::Colon),
    ('!', Tok::Bang),
];

fn single_char(c: char) -> Option<Tok> {
    SINGLE_CHARS
        .iter()
        .find(|(k, _)| *k == c)
        .map(|(_, t)| t.clone())
}

/// The error for a character no token starts with.
fn unsupported(c: char, pos: usize) -> ParseError {
    match c {
        '{' | '}' => syntax(pos, "array constants are not supported"),
        '[' | ']' => syntax(pos, "structured references are not supported"),
        '@' => syntax(pos, "`@` is not supported"),
        ';' => syntax(pos, "`;` is not a valid separator (use `,`)"),
        c => syntax(pos, format!("unexpected character `{c}`")),
    }
}
