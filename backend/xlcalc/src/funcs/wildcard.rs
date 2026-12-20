//! Excel wildcard patterns: `*` any run, `?` any single character, `~`
//! escapes the next character. Matching is case-insensitive and iterative
//! (no recursion, `O(text * pattern)` worst case).

use crate::coerce::lower_chars;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    Lit(char),
    One,
    Many,
}

#[derive(Debug, Clone)]
pub(crate) struct Wildcard {
    toks: Vec<Tok>,
    /// No wildcard in the pattern: plain case-insensitive equality.
    literal: bool,
}

/// Whether `s` contains `*`, `?` or `~`.
pub(crate) fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?', '~'])
}

impl Wildcard {
    pub(crate) fn new(pattern: &str) -> Self {
        let mut toks = Vec::new();
        let mut literal = true;
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            match c {
                // Consecutive `*` collapse into one.
                '*' if toks.last() == Some(&Tok::Many) => literal = false,
                '*' => {
                    literal = false;
                    toks.push(Tok::Many);
                }
                '?' => {
                    literal = false;
                    toks.push(Tok::One);
                }
                '~' => {
                    literal = false;
                    let next = chars.next().unwrap_or('~');
                    toks.extend(next.to_lowercase().map(Tok::Lit));
                }
                c => toks.extend(c.to_lowercase().map(Tok::Lit)),
            }
        }
        Self { toks, literal }
    }

    pub(crate) fn is_match(&self, text: &str) -> bool {
        if self.literal {
            return lower_chars(text)
                .map(Tok::Lit)
                .eq(self.toks.iter().copied());
        }
        let text: Vec<char> = lower_chars(text).collect();
        let (mut p, mut t) = (0, 0);
        let mut star: Option<(usize, usize)> = None;
        while t < text.len() {
            match self.toks.get(p) {
                Some(Tok::Lit(c)) if *c == text[t] => {
                    p += 1;
                    t += 1;
                }
                Some(Tok::One) => {
                    p += 1;
                    t += 1;
                }
                Some(Tok::Many) => {
                    star = Some((p, t));
                    p += 1;
                }
                _ => match star {
                    Some((sp, st)) => {
                        p = sp + 1;
                        t = st + 1;
                        star = Some((sp, st + 1));
                    }
                    None => return false,
                },
            }
        }
        while self.toks.get(p) == Some(&Tok::Many) {
            p += 1;
        }
        p == self.toks.len()
    }
}
