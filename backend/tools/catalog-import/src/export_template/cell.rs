//! Rewrite of one `<c>` element: unsharing and classifying formulas, dropping
//! those that read removed sheets, renumbering shared strings.

use std::collections::HashMap;

use xlcalc::ParseError;

use super::ExportTemplateError;
use export_model::{CellClass, ManifestCell, ScrubRules, ValueType};

use super::cell_raw::{Raw, cell_text, empty_cell, frozen, live, parse, visible_is, visible_v};
use super::manifest::classify;
use super::rows::RowCut;
use super::strings::StringsBuilder;
use super::xml::{attr_value, edit_start};
use crate::report::is_external;
use crate::shared_formulas::{MasterTexts, Masters};
use crate::xlsx::{SharedFormula, split_a1};

/// What the rewriter needs to know about the workbook.
pub(super) struct Env<'a> {
    pub sheet: &'a str,
    pub kept: &'a [&'a str],
    /// Defined names, lower-cased -> reference.
    pub names: &'a HashMap<String, String>,
    pub scrub: &'a ScrubRules,
    /// Ranges (`A21:B30`) whose cells are cleared whatever they hold.
    pub clear: &'a [&'a str],
    /// Rows cut from a kept sheet; references to them are moved.
    pub cut: RowCut<'a>,
}

impl Env<'_> {
    /// True if the cell `addr` lies in one of the cleared ranges.
    fn in_clear(&self, addr: &str) -> bool {
        let Some((col, row)) = xlcalc::addr::parse_a1(addr) else {
            return false;
        };
        self.clear.iter().any(|range| {
            let (a, b) = range.split_once(':').unwrap_or((range, range));
            match (xlcalc::addr::parse_a1(a), xlcalc::addr::parse_a1(b)) {
                (Some((c1, r1)), Some((c2, r2))) => {
                    (c1.min(c2)..=c1.max(c2)).contains(&col)
                        && (r1.min(r2)..=r1.max(r2)).contains(&row)
                }
                _ => false,
            }
        })
    }

    /// `formula` with defined names replaced by their references.
    pub fn substitute(&self, formula: &str) -> Result<String, ParseError> {
        xlcalc::substitute_names(formula, &|n| self.names.get(&n.to_lowercase()).cloned())
    }
}

/// A broken formula (`BF40-SUM(#REF!)`) whose cached value is `#REF!` too:
/// nothing can be computed, so the cell is exported empty.
fn is_ref_error(c: &Raw, f_text: &str) -> bool {
    f_text.contains("#REF!") && c.t.as_deref() == Some("e") && c.v.as_deref() == Some("#REF!")
}

pub(super) struct CellRewriter<'a> {
    env: &'a Env<'a>,
    masters: Masters,
    texts: MasterTexts,
    pub cells: Vec<ManifestCell>,
    /// Cells of the cleared ranges whose text named a removed sheet.
    pub clear_hits: usize,
    /// Cells exported empty because the source book holds `#REF!` there.
    pub notes: Vec<String>,
}

impl<'a> CellRewriter<'a> {
    pub fn new(env: &'a Env<'a>) -> Self {
        Self {
            env,
            masters: Masters::default(),
            texts: MasterTexts::default(),
            cells: Vec::new(),
            clear_hits: 0,
            notes: Vec::new(),
        }
    }

    fn error(&self, cell: &str, why: impl std::fmt::Display) -> ExportTemplateError {
        ExportTemplateError::Formula {
            sheet: self.env.sheet.to_owned(),
            cell: cell.to_owned(),
            why: why.to_string(),
        }
    }

    /// An empty styled cell only needs its new address.
    fn rewrite_empty(&self, raw: &str) -> Result<String, ExportTemplateError> {
        if self.env.cut.on(self.env.sheet).is_empty() {
            return Ok(raw.to_owned());
        }
        let (cut, sheet) = (self.env.cut, self.env.sheet);
        edit_start(raw, |a| {
            for (_, v) in a.iter_mut().filter(|(k, _)| k == "r") {
                *v = cut.address(sheet, v);
            }
        })
    }

    pub fn rewrite(
        &mut self,
        raw: &str,
        strings: &mut StringsBuilder<'_>,
    ) -> Result<String, ExportTemplateError> {
        let Some(mut c) = parse(raw)? else {
            return self.rewrite_empty(raw);
        };
        c.at = self.env.cut.address(self.env.sheet, &c.r);
        let value_type = match c.t.as_deref() {
            Some("s" | "str" | "inlineStr" | "d" | "e") => ValueType::Text,
            Some("b") => ValueType::Bool,
            _ => ValueType::Number,
        };
        let in_clear = self.env.in_clear(&c.r);
        if in_clear && self.env.scrub.mentions_sheet(&cell_text(&c, strings)) {
            self.clear_hits += 1;
        }
        match &c.f {
            Some((_, f_text)) if is_ref_error(&c, f_text) => {
                self.notes.push(format!(
                    "{} {}: в исходной книге #REF!, ячейка выгружается пустой",
                    self.env.sheet, c.r
                ));
                self.rewrite_constant(&c, strings, (true, value_type))
            }
            None => self.rewrite_constant(&c, strings, (in_clear, value_type)),
            Some((f_attrs, f_text)) => {
                self.rewrite_formula(&c, (f_attrs, f_text), (in_clear, value_type))
            }
        }
    }

    /// A constant that is only a removed sheet name or an internal address, or
    /// that lies in a cleared range, stays empty (styled) and is marked as
    /// blanked.
    fn rewrite_constant(
        &mut self,
        c: &Raw,
        strings: &mut StringsBuilder<'_>,
        (in_clear, value_type): (bool, ValueType),
    ) -> Result<String, ExportTemplateError> {
        let xml = if in_clear {
            None
        } else {
            self.constant(c, strings)?
        };
        let blanked = xml.is_none();
        self.cells.push(ManifestCell {
            addr: c.at.clone(),
            class: CellClass::Constant,
            formula: None,
            value_type,
            has_cached_value: !blanked,
            blanked,
        });
        Ok(xml.unwrap_or_else(|| empty_cell(c)))
    }

    /// A formula cell: kept live, or frozen to its cached value.
    fn rewrite_formula(
        &mut self,
        c: &Raw,
        (f_attrs, f_text): (&[(String, String)], &str),
        (in_clear, value_type): (bool, ValueType),
    ) -> Result<String, ExportTemplateError> {
        let scrub = self.env.scrub;
        let had_value = c.v.as_deref().is_some_and(|v| !v.is_empty()) || c.is.is_some();
        let (formula, class) = self.formula(c, f_attrs, f_text)?;
        let live_formula = class == CellClass::FormulaSelfContained;
        self.refuse_removed_sheet(c, &formula, live_formula)?;
        let (xml, cached) =
            formula_markup(c, &formula, (in_clear, live_formula, value_type), scrub);
        self.cells.push(ManifestCell {
            addr: c.at.clone(),
            class,
            formula: Some(formula),
            value_type,
            has_cached_value: cached,
            blanked: in_clear || (!live_formula && !cached && had_value),
        });
        Ok(xml)
    }

    /// A live formula must not read a sheet that is not exported.
    fn refuse_removed_sheet(
        &self,
        c: &Raw,
        formula: &str,
        live_formula: bool,
    ) -> Result<(), ExportTemplateError> {
        match self
            .env
            .scrub
            .mentioned_sheet(formula)
            .filter(|_| live_formula)
        {
            Some(name) => Err(ExportTemplateError::FormulaMentionsRemovedSheet {
                sheet: self.env.sheet.to_owned(),
                cell: c.r.clone(),
                name: name.to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// Unshared, name-substituted formula text and its class.
    fn formula(
        &mut self,
        c: &Raw,
        f_attrs: &[(String, String)],
        f_text: &str,
    ) -> Result<(String, CellClass), ExportTemplateError> {
        let (col, _, row) = split_a1(&c.r).ok_or_else(|| self.error(&c.r, "bad cell reference"))?;
        let (base, dc, dr) = self.source(c, (col, row), (f_attrs, f_text))?;
        let (formula, external) = self.normalised(c, &base, (dc, dr))?;
        let class = if external {
            CellClass::FormulaExternal
        } else {
            classify(&formula, self.env.kept).map_err(|e| self.error(&c.r, e))?
        };
        if external || self.env.cut.rows.is_empty() {
            return Ok((formula, class));
        }
        Ok((self.moved_by_cut(c, &formula, (class, row))?, class))
    }

    /// `formula` of the cell in `row` with the row cut applied.
    fn moved_by_cut(
        &self,
        c: &Raw,
        formula: &str,
        (class, row): (CellClass, u32),
    ) -> Result<String, ExportTemplateError> {
        let moved = self
            .env
            .cut
            .formula(self.env.sheet, formula)
            .map_err(|e| self.error(&c.r, e))?;
        // A cut row is thrown away, so what its own formulas read does not matter.
        let in_cut_row = self.env.cut.on(self.env.sheet).contains(&row);
        if class == CellClass::FormulaSelfContained && moved.contains("#REF!") && !in_cut_row {
            return Err(self.error(&c.r, "a live formula reads a row marked «Удалить»"));
        }
        Ok(moved)
    }

    /// The text this cell's formula is derived from, and the offset from the
    /// cell that holds it (non-zero for a shared-formula child).
    fn source(
        &mut self,
        c: &Raw,
        (col, row): (&str, u32),
        (f_attrs, f_text): (&[(String, String)], &str),
    ) -> Result<(String, i64, i64), ExportTemplateError> {
        let shared = (attr_value(f_attrs, "t") == Some("shared"))
            .then(|| attr_value(f_attrs, "si"))
            .flatten()
            .map(|si| SharedFormula {
                si: si.to_owned(),
                master: !f_text.is_empty(),
                range: attr_value(f_attrs, "ref").map(str::to_owned),
            });
        let text = match &shared {
            Some(sh) => self.texts.resolve(&sh.si, f_text),
            None => f_text.to_owned(),
        };
        let source = self
            .masters
            .source_at((col, row), Some(&text), shared.as_ref())
            .map_err(|e| self.error(&c.r, e))?;
        let Some((base, dc, dr)) = source else {
            return Err(self.error(&c.r, "formula without text"));
        };
        Ok((base.to_owned(), dc, dr))
    }

    /// `base` with names substituted and moved by `(dc, dr)`; true if it reads
    /// another workbook.
    fn normalised(
        &self,
        c: &Raw,
        base: &str,
        (dc, dr): (i64, i64),
    ) -> Result<(String, bool), ExportTemplateError> {
        let sub = self.env.substitute(base).map_err(|e| self.error(&c.r, e))?;
        let external = is_external(&sub);
        let shifted = if (dc, dr) == (0, 0) {
            xlcalc::parse(&sub).map(|_| sub.clone())
        } else {
            xlcalc::translate(&sub, dc, dr)
        };
        match shifted {
            Ok(f) => Ok((f, external)),
            // An external formula may use names or syntax this workbook does
            // not define; its value is the cache either way.
            Err(_) if external => Ok((sub, external)),
            Err(e) => Err(self.error(&c.r, e)),
        }
    }
}

/// The markup of a formula cell and whether it keeps a cached value: empty in
/// a cleared range, live when self-contained, otherwise frozen to its value.
fn formula_markup(
    c: &Raw,
    formula: &str,
    (in_clear, live_formula, value_type): (bool, bool, ValueType),
    scrub: &ScrubRules,
) -> (String, bool) {
    if in_clear {
        return (empty_cell(c), false);
    }
    if live_formula {
        let cached = visible_v(c, scrub).is_some() || visible_is(c, scrub).is_some();
        return (live(c, formula, scrub), cached);
    }
    frozen(c, value_type, scrub).map_or_else(|| (empty_cell(c), false), |xml| (xml, true))
}

mod constant;

#[cfg(test)]
mod tests;
