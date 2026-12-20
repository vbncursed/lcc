//! `<conditionalFormatting>` after the row cut.

use super::{ALL_CUT, ANCHOR_CUT, FORMULA_CUT, Fate, RowCut};
use crate::export_template::ExportTemplateError;
use crate::export_template::xml::{Child, attr_value, attrs_of, esc_text, split, text_of};

impl RowCut<'_> {
    /// `<conditionalFormatting>` with its range and formulas moved. A rule
    /// whose first rows are cut keeps the surviving rows, its formulas rebased
    /// to the new top-left cell; it is dropped (with the reason) when all its
    /// rows are cut or a formula reads a cut row or cannot be moved.
    pub fn conditional(&self, own: &str, raw: &str) -> Result<Fate, ExportTemplateError> {
        let doc = split(raw)?;
        let sqref = attr_value(&attrs_of(doc.head)?, "sqref")
            .unwrap_or_default()
            .to_owned();
        let drop = |why: &str| Ok(Fate::Dropped(format!("conditional format {sqref}: {why}")));
        let Some(head) = self.with_sqref(own, doc.head, "sqref")? else {
            return drop(ALL_CUT);
        };
        let Some(shift) = self.anchor_shift(own, &sqref) else {
            return drop(ANCHOR_CUT);
        };
        let Some(rules) = self.rebased_rules(own, &doc.children, shift)? else {
            return drop(FORMULA_CUT);
        };
        let mut out = head;
        out.push_str(&rules);
        out.push_str(doc.tail);
        Ok(Fate::Kept(out))
    }

    /// The `cfRule` children moved by the cut; `None` if a formula cannot survive it.
    fn rebased_rules(
        &self,
        own: &str,
        rules: &[Child<'_>],
        shift: u32,
    ) -> Result<Option<String>, ExportTemplateError> {
        let mut out = String::new();
        for rule in rules {
            let Some(part) = self.rebased_rule(own, rule.raw, shift)? else {
                return Ok(None);
            };
            out.push_str(&part);
        }
        Ok(Some(out))
    }

    /// One `cfRule` moved by the cut; `None` if a formula cannot survive it.
    fn rebased_rule(
        &self,
        own: &str,
        raw: &str,
        shift: u32,
    ) -> Result<Option<String>, ExportTemplateError> {
        let r = split(raw)?;
        let mut out = String::from(r.head);
        for f in &r.children {
            let Some(part) = self.rule_part(own, f, shift)? else {
                return Ok(None);
            };
            out.push_str(&part);
        }
        out.push_str(r.tail);
        Ok(Some(out))
    }

    /// One child of a conditional-format rule: a `formula` rebased, anything
    /// else as it is; `None` if the formula cannot survive the cut.
    fn rule_part(
        &self,
        own: &str,
        f: &Child<'_>,
        shift: u32,
    ) -> Result<Option<String>, ExportTemplateError> {
        if f.local() != "formula" {
            return Ok(Some(f.raw.to_owned()));
        }
        let old = text_of(f.raw)?;
        Ok(match self.rebased(own, &old, shift) {
            Ok(new) if !new.contains("#REF!") || old.contains("#REF!") => {
                Some(format!("<{0}>{1}</{0}>", f.name, esc_text(&new)))
            }
            _ => None,
        })
    }
}
