//! Text scrub rules: what must never reach an exported file as text.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// What must never reach an exported file as text: the names of the sheets
/// that are not in the template, internal URLs, UNC and workbook paths. The
/// template carries it so the exporter runs the same cleaning over every text
/// value it writes ([`ScrubRules::scrub_text`]).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScrubRules {
    /// Names of the sheets of the source workbook that are not kept.
    pub removed_sheets: Vec<String>,
}

impl ScrubRules {
    #[must_use]
    pub fn new(mut removed_sheets: Vec<String>) -> Self {
        for n in &mut removed_sheets {
            *n = n.trim().to_owned();
        }
        removed_sheets.retain(|n| !n.is_empty());
        removed_sheets.sort();
        removed_sheets.dedup();
        Self { removed_sheets }
    }

    /// `text` as it may be written to a file: a text that is just the name of
    /// a removed sheet becomes empty; internal URLs (host `.local`), UNC paths
    /// and paths to workbook files are cut out, the rest is kept.
    #[must_use]
    pub fn scrub_text<'t>(&self, text: &'t str) -> Cow<'t, str> {
        if self.names_sheet(text) {
            return Cow::Borrowed("");
        }
        let clean = strip_capex_attribution(&scrub_addresses(text));
        if clean == text {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(clean)
        }
    }

    /// True if `text` is exactly (ignoring outer blanks) a removed sheet name.
    #[must_use]
    pub fn names_sheet(&self, text: &str) -> bool {
        let t = text.trim();
        self.removed_sheets.iter().any(|n| n == t)
    }

    /// True if `text` contains the name of a removed sheet as a whole word
    /// (not inside a longer word: a sheet `Q` is not in `Quick`).
    #[must_use]
    pub fn mentions_sheet(&self, text: &str) -> bool {
        self.mentioned_sheet(text).is_some()
    }

    /// A removed sheet name that occurs in `text` as a whole word, if any.
    #[must_use]
    pub fn mentioned_sheet(&self, text: &str) -> Option<&str> {
        self.removed_sheets
            .iter()
            .map(String::as_str)
            .find(|n| contains_word(text, n))
    }

    /// `text` cleaned, owned.
    #[must_use]
    pub fn text(&self, s: &str) -> String {
        self.scrub_text(s).into_owned()
    }

    /// True if cleaning `s` removed something and nothing visible is left.
    #[must_use]
    pub fn blanks(&self, s: &str) -> bool {
        let clean = self.scrub_text(s);
        *clean != *s && clean.trim().is_empty()
    }
}

fn strip_capex_attribution(text: &str) -> String {
    if text
        .trim_start()
        .starts_with("Удельная стоимость за км для")
        && text.contains("по данным ИТ САРЕХ")
        && let Some((_, remainder)) = text.split_once("):")
    {
        return remainder.trim_start().to_owned();
    }
    let mut out = text.to_owned();
    while let Some(pos) = out.find("по данным ИТ САРЕХ") {
        let start = out[..pos]
            .rfind('(')
            .filter(|&i| !out[i..pos].contains(')'));
        if let Some(start) = start
            && let Some(end) = out[pos..].find(')')
        {
            let begin =
                start.saturating_sub(usize::from(start > 0 && out.as_bytes()[start - 1] == b' '));
            out.replace_range(begin..=pos + end, "");
            continue;
        }
        let begin = if pos > 0 && out.as_bytes()[pos - 1] == b' ' {
            pos - 1
        } else {
            pos
        };
        out.replace_range(begin..pos + "по данным ИТ САРЕХ".len(), "");
    }
    out
}

/// Removes internal URLs (`http(s)://...local/...`), UNC paths
/// (`\\host\share...`, through the end of the line) and paths of workbook
/// files (`/dir/book.xlsx`, `C:\dir\book.xlsx`), keeping the rest of the text.
fn scrub_addresses(s: &str) -> String {
    if !(s.contains("://") || s.contains("\\\\") || s.to_ascii_lowercase().contains(".xls")) {
        return s.to_owned();
    }
    strip_xlsx_paths(&strip_unc(&strip_urls(s)))
}

fn strip_urls(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while let Some(rel) = lower[at..].find("://") {
        let colon = at + rel;
        // Scheme: the letters right before `://`.
        // Bytewise: any byte >= 0x80 is non-alphabetic, so `i + 1` is a char boundary.
        let start = lower.as_bytes()[..colon]
            .iter()
            .rposition(|b| !b.is_ascii_alphabetic())
            .map_or(0, |i| i + 1);
        let end = lower[colon..]
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '<' | '>'))
            .map_or(lower.len(), |i| colon + i);
        let url = &lower[colon + 3..end];
        let host = url.split(['/', '?', '#']).next().unwrap_or("");
        if start < colon && host.contains(".local") {
            out.push_str(&s[at..start]);
        } else {
            out.push_str(&s[at..end]);
        }
        at = end;
    }
    out.push_str(&s[at..]);
    out
}

fn strip_unc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("\\\\") {
        let after = &rest[i + 2..];
        if after.chars().next().is_none_or(char::is_whitespace) {
            out.push_str(&rest[..i + 2]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..i]);
        rest = after.find(['\n', '\r']).map_or("", |j| &after[j..]);
    }
    out.push_str(rest);
    out
}

fn strip_xlsx_paths(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    for (a, b) in xlsx_path_cuts(&chars) {
        // A path found inside an earlier cut's backward scan is already gone.
        if a >= at {
            out.extend(&chars[at..a]);
            at = b;
        }
    }
    out.extend(&chars[at..]);
    out
}

/// `(start, end)` char ranges of paths that end in `.xls`, `.xlsx`, `.xlsm`
/// or `.xlsb`: from the last blank before the first `/` or `\` of the
/// run (bounded by a quote, bracket or line end) through the extension.
fn xlsx_path_cuts(chars: &[char]) -> Vec<(usize, usize)> {
    let mut cuts = Vec::new();
    let mut k = 0;
    while k + 4 <= chars.len() {
        let ext = || chars[k..k + 4].iter().map(char::to_ascii_lowercase);
        if !ext().eq(['.', 'x', 'l', 's']) {
            k += 1;
            continue;
        }
        let mut end = k + 4;
        if chars
            .get(end)
            .is_some_and(|c| matches!(c.to_ascii_lowercase(), 'x' | 'm' | 'b'))
        {
            end += 1;
        }
        if chars.get(end).is_some_and(|c| c.is_alphanumeric()) {
            k += 1;
            continue;
        }
        if let Some(start) = path_start(chars, k) {
            cuts.push((start, end));
        }
        k = end;
    }
    cuts
}

/// Where the path that ends at `ext` (index of its `.xls`) starts, if it has
/// a directory part.
fn path_start(chars: &[char], ext: usize) -> Option<usize> {
    let stop = |c: char| {
        matches!(
            c,
            '\n' | '\r' | '"' | '<' | '>' | '|' | '*' | '?' | '[' | '('
        )
    };
    let mut j = ext;
    while j > 0 && !stop(chars[j - 1]) {
        j -= 1;
    }
    let first_sep = (j..ext).find(|&p| matches!(chars[p], '/' | '\\'))?;
    let mut q = first_sep;
    while q > j && !chars[q - 1].is_whitespace() {
        q -= 1;
    }
    Some(q)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `name` occurs in `text` with no word character right before or after it
/// (only where `name` itself starts or ends with one).
fn contains_word(text: &str, name: &str) -> bool {
    let (first, last) = (name.chars().next(), name.chars().next_back());
    text.match_indices(name).any(|(i, m)| {
        let before = text[..i].chars().next_back();
        let after = text[i + m.len()..].chars().next();
        let glued = |edge: Option<char>, beyond: Option<char>| {
            edge.is_some_and(is_word) && beyond.is_some_and(is_word)
        };
        !glued(first, before) && !glued(last, after)
    })
}
