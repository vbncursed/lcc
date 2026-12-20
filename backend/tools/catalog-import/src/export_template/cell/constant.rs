//! The constant (non-formula) cells of a sheet.

use export_model::ScrubRules;

use super::CellRewriter;
use crate::export_template::ExportTemplateError;
use crate::export_template::cell_raw::{Raw, open, value_tag};
use crate::export_template::sanitize::ScrubMarkup;
use crate::export_template::strings::StringsBuilder;
use crate::export_template::xml::text_of;

impl CellRewriter<'_> {
    /// A shared-string cell re-indexed into the new table; `None` if it is scrubbed to empty.
    fn shared_string_cell(
        &self,
        c: &Raw,
        strings: &mut StringsBuilder<'_>,
    ) -> Result<Option<String>, ExportTemplateError> {
        let bad = || ExportTemplateError::BadSharedString {
            sheet: self.env.sheet.to_owned(),
            cell: c.r.clone(),
        };
        let old =
            c.v.as_deref()
                .and_then(|v| v.trim().parse::<usize>().ok())
                .ok_or_else(bad)?;
        if self.env.scrub.blanks(&strings.plain(old)) {
            return Ok(None);
        }
        let new = strings.index(old).ok_or_else(bad)?;
        Ok(Some(format!("{}<v>{new}</v></c>", open(c, c.t.as_deref()))))
    }

    /// The constant as markup; `None` if cleaning leaves it empty.
    pub(super) fn constant(
        &self,
        c: &Raw,
        strings: &mut StringsBuilder<'_>,
    ) -> Result<Option<String>, ExportTemplateError> {
        let scrub = self.env.scrub;
        if c.t.as_deref() == Some("s") {
            return self.shared_string_cell(c, strings);
        }
        if is_blank_text(c, scrub) {
            return Ok(None);
        }
        let mut out = open(c, c.t.as_deref());
        if let Some(v) = &c.v {
            out.push_str(&value_tag(v, c.t.as_deref(), scrub));
        }
        if let Some(is) = &c.is {
            out.push_str(&scrub.markup(is));
        }
        out.push_str("</c>");
        Ok(Some(out))
    }
}

/// A text-like constant that scrubbing leaves empty.
fn is_blank_text(c: &Raw, scrub: &ScrubRules) -> bool {
    let texty = matches!(c.t.as_deref(), Some("str" | "inlineStr" | "d"));
    let v_blank = c.v.as_deref().is_some_and(|v| scrub.blanks(v));
    let is_blank =
        c.is.as_deref()
            .is_some_and(|is| scrub.blanks(&text_of(is).unwrap_or_default()));
    texty && (v_blank || is_blank)
}
