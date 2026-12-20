//! Deleting rows from the template: the leftover rows the workbook author
//! marked «Удалить» are cut out of the model sheet, so every address and
//! reference below them moves up. Sheet markup and formulas follow here; the
//! manifest keeps the cut rows (`ManifestSheet::deleted_rows`) so the exporter
//! can still map template cells to the calc model, which keeps the original
//! addresses.

use export_model::{shift_end, shift_start, template_row};
use xlcalc::ParseError;

use super::ExportTemplateError;
use super::xml::{attr_value, attrs_of, edit_start, split};
use crate::xlsx::split_a1;

/// Rows (ascending, original numbering) cut from one sheet.
#[derive(Clone, Copy)]
pub(super) struct RowCut<'a> {
    pub sheet: &'a str,
    pub rows: &'a [u32],
}

/// What became of a rule (conditional format, validation) after the cut.
pub(super) enum Fate {
    Kept(String),
    /// Dropped; the text says which rule and why, for the report.
    Dropped(String),
}

pub(super) const ALL_CUT: &str = "all its rows are marked «Удалить»";
pub(super) const ANCHOR_CUT: &str = "its first range is entirely marked «Удалить»";
pub(super) const FORMULA_CUT: &str = "a formula reads a row marked «Удалить» or cannot be moved";

/// Letters (with `$`) and row of an address part (`C26`, `$C$26`); `None` for a
/// whole-column end or anything that is not an address.
fn split_addr(part: &str) -> Option<(&str, u32)> {
    split_a1(part).map(|(col, _, row)| (col, row))
}

/// Functions the evaluator lacks are parsed under these names, then put back.
const STAND_INS: [&str; 4] = ["SUM", "AVERAGE", "AND", "OR"];

/// `text` with calls of `name` renamed to a stand-in not yet used in it;
/// `None` if there is none or nothing changes.
fn stand_in_for(text: &str, name: &str) -> Option<(&'static str, String)> {
    let upper = text.to_uppercase();
    STAND_INS
        .iter()
        .find(|s| !upper.contains(*s))
        .map(|s| (*s, text.replace(&format!("{name}("), &format!("{s}("))))
        .filter(|(_, t)| t != text)
}

fn restore_functions(moved: String, swapped: &[(String, &str)]) -> String {
    swapped.iter().fold(moved, |out, (name, stand_in)| {
        out.replace(&format!("{stand_in}("), &format!("{name}("))
    })
}

/// An XML namespace prefix (`xdr`), as opposed to `/xdr` or text.
fn is_prefix(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl RowCut<'_> {
    /// The rows cut from the sheet `own`.
    pub fn on(&self, own: &str) -> &[u32] {
        if own.to_lowercase() == self.sheet.to_lowercase() {
            self.rows
        } else {
            &[]
        }
    }

    /// `formula` (written on `own`) with its references to the cut sheet
    /// moved up; a reference to a cut row becomes `#REF!`.
    pub fn formula(&self, own: &str, formula: &str) -> Result<String, ParseError> {
        self.rebased(own, formula, 0)
    }

    /// Like [`RowCut::formula`] for a formula that is relative to the top-left
    /// cell of a range: its relative references first move down by `shift`
    /// rows, the distance to the cell that is the range's new top-left.
    pub fn rebased(&self, own: &str, formula: &str, shift: u32) -> Result<String, ParseError> {
        // Conditional formats and validations may call functions the
        // evaluator lacks (`LEFT`); each is parsed as a stand-in function
        // that is put back afterwards (variadic ones, which the evaluator
        // knows). Unknown functions cannot live in the evaluator's AST (`Func`
        // is a closed enum, so a lenient `delete_row` is not cheap): this stays
        // textual, with at most four distinct unknown functions per formula.
        let mut text = formula.to_owned();
        let mut swapped: Vec<(String, &str)> = Vec::new();
        loop {
            let moved = self.shifted(own, &text, shift);
            let Err(ParseError::UnsupportedFunction(name)) = moved else {
                return Ok(restore_functions(moved?, &swapped));
            };
            let Some((stand_in, t)) = stand_in_for(&text, &name) else {
                return Err(ParseError::UnsupportedFunction(name));
            };
            swapped.push((name, stand_in));
            text = t;
        }
    }

    /// `text` moved down by `shift` rows, then with every cut row deleted.
    fn shifted(&self, own: &str, text: &str, shift: u32) -> Result<String, ParseError> {
        let start = if shift == 0 {
            text.to_owned()
        } else {
            xlcalc::translate(text, 0, i64::from(shift))?
        };
        // Highest row first, so the lower numbers are still the original ones.
        self.rows.iter().rev().try_fold(start, |f, &row| {
            xlcalc::delete_row(&f, own, self.sheet, row)
        })
    }

    /// Rows from the top-left cell of the first range of `sqref` to its first
    /// row that survives the cut (what its relative formulas must be moved
    /// by); `None` if that whole range is cut. A rule's formulas are written
    /// for that top-left cell. (Shortcut: with several ranges only the first
    /// one anchors; if it is cut away the rule is dropped.)
    pub fn anchor_shift(&self, own: &str, sqref: &str) -> Option<u32> {
        let rows = self.on(own);
        let first = sqref.split_whitespace().next()?;
        let (a, b) = first.split_once(':').unwrap_or((first, first));
        let (Some((_, lo)), Some((_, hi))) = (split_addr(a), split_addr(b)) else {
            return Some(0);
        };
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        let cut = u32::try_from((lo..=hi).take_while(|r| rows.contains(r)).count()).ok()?;
        (lo + cut <= hi).then_some(cut)
    }

    /// One address or range (`C26`, `A5:D9`) of the sheet `own`; `None` if
    /// only cut rows were in it.
    pub fn range(&self, own: &str, part: &str) -> Option<String> {
        let rows = self.on(own);
        let (a, b) = part.split_once(':').unwrap_or((part, part));
        let (Some((col_a, lo)), Some((col_b, hi))) = (split_addr(a), split_addr(b)) else {
            return Some(part.to_owned());
        };
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        let (from, to) = (shift_start(rows, lo), shift_end(rows, hi));
        if from > to || to == 0 {
            return None;
        }
        Some(if (col_a, from) == (col_b, to) {
            format!("{col_a}{from}")
        } else {
            format!("{col_a}{from}:{col_b}{to}")
        })
    }

    /// A space separated `sqref`; `None` if nothing is left of it.
    pub fn sqref(&self, own: &str, sqref: &str) -> Option<String> {
        let kept: Vec<String> = sqref
            .split_whitespace()
            .filter_map(|p| self.range(own, p))
            .collect();
        (!kept.is_empty()).then(|| kept.join(" "))
    }

    /// The attribute `key` of the first element of `raw` shifted as an
    /// `sqref`; `None` if nothing is left of it.
    fn with_sqref(
        &self,
        own: &str,
        raw: &str,
        key: &str,
    ) -> Result<Option<String>, ExportTemplateError> {
        if self.on(own).is_empty() {
            return Ok(Some(raw.to_owned()));
        }
        let attrs = attrs_of(raw)?;
        let Some(old) = attr_value(&attrs, key) else {
            return Ok(Some(raw.to_owned()));
        };
        let Some(new) = self.sqref(own, old) else {
            return Ok(None);
        };
        edit_start(raw, |a| {
            a.iter_mut()
                .filter(|(k, _)| k == key)
                .for_each(|(_, v)| v.clone_from(&new));
        })
        .map(Some)
    }

    /// `<dimension>`.
    pub fn dimension(&self, own: &str, raw: &str) -> Result<String, ExportTemplateError> {
        Ok(self
            .with_sqref(own, raw, "ref")?
            .unwrap_or_else(|| raw.to_owned()))
    }

    /// `<mergeCells>` without the merges inside cut rows or left with one cell.
    pub fn merge_cells(&self, own: &str, raw: &str) -> Result<String, ExportTemplateError> {
        if self.on(own).is_empty() {
            return Ok(raw.to_owned());
        }
        let doc = split(raw)?;
        let mut items = String::new();
        let mut count = 0;
        for m in &doc.children {
            if let Some(new) = self.kept_merge(own, m.raw)? {
                items.push_str(&new);
                count += 1;
            }
        }
        if count == 0 {
            return Ok(String::new());
        }
        let head = edit_start(doc.head, |a| {
            a.iter_mut()
                .filter(|(k, _)| k == "count")
                .for_each(|(_, v)| *v = count.to_string());
        })?;
        Ok(format!("{head}{items}{}", doc.tail))
    }

    /// A `<mergeCell>` moved by the cut; `None` if it is gone or has one cell left.
    fn kept_merge(&self, own: &str, raw: &str) -> Result<Option<String>, ExportTemplateError> {
        let Some(new) = self.with_sqref(own, raw, "ref")? else {
            return Ok(None);
        };
        let spans = attr_value(&attrs_of(&new)?, "ref").is_some_and(|r| r.contains(':'));
        Ok(spans.then_some(new))
    }

    /// `<ignoredErrors>` without the entries of cut rows.
    pub fn ignored_errors(&self, own: &str, raw: &str) -> Result<String, ExportTemplateError> {
        if self.on(own).is_empty() {
            return Ok(raw.to_owned());
        }
        let doc = split(raw)?;
        let mut items = String::new();
        for e in &doc.children {
            items.push_str(&self.with_sqref(own, e.raw, "sqref")?.unwrap_or_default());
        }
        Ok(if items.is_empty() {
            String::new()
        } else {
            format!("{}{items}{}", doc.head, doc.tail)
        })
    }

    /// A hyperlink with its `ref` and `location` moved; `None` if its `ref`
    /// lies only in cut rows or its `location` points into one.
    pub fn hyperlink(&self, own: &str, raw: &str) -> Result<Option<String>, ExportTemplateError> {
        let mut gone = false;
        let moved = edit_start(raw, |a| {
            for (k, v) in a.iter_mut() {
                gone |= self.move_link_attr(own, k, v);
            }
        })?;
        Ok((!gone).then_some(moved))
    }

    /// Moves one hyperlink attribute in place; `true` if the link points only into cut rows.
    fn move_link_attr(&self, own: &str, key: &str, v: &mut String) -> bool {
        match key {
            "ref" => match self.sqref(own, v) {
                Some(new) => {
                    *v = new;
                    false
                }
                None => true,
            },
            "location" => match self.formula(own, v) {
                Ok(new) => {
                    let gone = new.contains("#REF!") && !v.contains("#REF!");
                    *v = new;
                    gone
                }
                Err(_) => false,
            },
            _ => false,
        }
    }

    /// A drawing of the sheet `own` with its anchors (0-based rows) moved.
    /// The `row` element is found under any namespace prefix.
    pub fn drawing(&self, own: &str, xml: &str) -> String {
        let rows = self.on(own);
        let (mut out, mut rest) = (String::new(), xml);
        while let Some(i) = rest.find(":row>") {
            let (head, tail) = rest.split_at(i + ":row>".len());
            out.push_str(head);
            let end = tail.find('<').unwrap_or(tail.len());
            let is_open = head[..i]
                .rsplit_once('<')
                .is_some_and(|(_, p)| is_prefix(p));
            match tail[..end].trim().parse::<u32>() {
                // 0-based anchor row `n` is the 1-based row `n + 1`.
                Ok(n) if is_open => out.push_str(&(shift_start(rows, n + 1) - 1).to_string()),
                _ => out.push_str(&tail[..end]),
            }
            rest = &tail[end..];
        }
        out.push_str(rest);
        out
    }

    /// The template address of the source cell `addr`.
    pub fn address(&self, own: &str, addr: &str) -> String {
        match split_addr(addr) {
            Some((col, row)) => template_row(self.on(own), row)
                .map_or_else(|| addr.to_owned(), |row| format!("{col}{row}")),
            None => addr.to_owned(),
        }
    }
}

mod conditional;
#[cfg(test)]
mod tests;
