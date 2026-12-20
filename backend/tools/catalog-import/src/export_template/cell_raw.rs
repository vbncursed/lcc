//! The parts of one `<c>` element as read, and the markup written for it.

use export_model::{ScrubRules, ValueType};

use super::ExportTemplateError;
use super::sanitize::ScrubMarkup;
use super::strings::StringsBuilder;
use super::xml::{Child, attr_value, attrs_of, esc_text, split, tag, text_of};
use crate::xlsx::{XlsxError, split_a1};

pub(super) struct Raw {
    /// Address in the source sheet.
    pub r: String,
    /// Address in the template (differs below a cut row).
    pub at: String,
    pub s: Option<String>,
    pub t: Option<String>,
    pub v: Option<String>,
    pub f: Option<(Vec<(String, String)>, String)>,
    pub is: Option<String>,
}

/// The visible text of a cell as it is in the source (shared string, inline
/// string or cached value).
pub(super) fn cell_text(c: &Raw, strings: &StringsBuilder<'_>) -> String {
    if c.t.as_deref() == Some("s") {
        return c
            .v
            .as_deref()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .map_or_default(|i| strings.plain(i));
    }
    match &c.is {
        Some(is) => text_of(is).unwrap_or_default(),
        None => c.v.clone().unwrap_or_default(),
    }
}

pub(super) fn parse(raw: &str) -> Result<Option<Raw>, ExportTemplateError> {
    let doc = split(raw)?;
    let a = attrs_of(doc.head)?;
    let r = attr_value(&a, "r").unwrap_or_default();
    if split_a1(r).is_none() {
        return Err(XlsxError::BadCellRef(r.to_owned()).into());
    }
    let mut c = Raw {
        r: r.to_owned(),
        at: String::new(),
        s: attr_value(&a, "s").map(str::to_owned),
        t: attr_value(&a, "t").map(str::to_owned),
        v: None,
        f: None,
        is: None,
    };
    for child in &doc.children {
        c.read_child(child)?;
    }
    Ok((c.v.is_some() || c.f.is_some() || c.is.is_some()).then_some(c))
}

impl Raw {
    /// Takes the content of one child element (`v`, `f`, `is`); others are ignored.
    fn read_child(&mut self, child: &Child<'_>) -> Result<(), ExportTemplateError> {
        match child.local() {
            "v" => self.v = Some(text_of(child.raw)?),
            "f" => self.f = Some((attrs_of(child.raw)?, text_of(child.raw)?)),
            "is" => self.is = Some(child.raw.to_owned()),
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn open(c: &Raw, t: Option<&str>) -> String {
    let mut attrs = vec![("r".to_owned(), c.at.clone())];
    if let Some(s) = &c.s {
        attrs.push(("s".to_owned(), s.clone()));
    }
    if let Some(t) = t {
        attrs.push(("t".to_owned(), t.to_owned()));
    }
    tag("c", &attrs, false)
}

/// `<v>` of a value; text-like values are scrubbed.
pub(super) fn value_tag(v: &str, t: Option<&str>, scrub: &ScrubRules) -> String {
    let text = if matches!(t, Some("str" | "inlineStr" | "d")) {
        scrub.text(v)
    } else {
        v.to_owned()
    };
    if text.trim().len() == text.len() {
        format!("<v>{}</v>", esc_text(&text))
    } else {
        format!("<v xml:space=\"preserve\">{}</v>", esc_text(&text))
    }
}

pub(super) fn empty_cell(c: &Raw) -> String {
    let mut attrs = vec![("r".to_owned(), c.at.clone())];
    if let Some(s) = &c.s {
        attrs.push(("s".to_owned(), s.clone()));
    }
    tag("c", &attrs, true)
}

/// The cached value of a formula cell, if there is one worth keeping.
pub(super) fn visible_v<'c>(c: &'c Raw, scrub: &ScrubRules) -> Option<&'c str> {
    let v = c.v.as_deref().filter(|v| !v.is_empty())?;
    let texty = matches!(c.t.as_deref(), Some("str" | "inlineStr" | "d"));
    (!(texty && scrub.blanks(v))).then_some(v)
}

pub(super) fn visible_is<'c>(c: &'c Raw, scrub: &ScrubRules) -> Option<&'c str> {
    let is = c.is.as_deref()?;
    (!scrub.blanks(&text_of(is).ok()?)).then_some(is)
}

/// A kept formula with its cached value.
pub(super) fn live(c: &Raw, formula: &str, scrub: &ScrubRules) -> String {
    let mut out = open(c, c.t.as_deref());
    out.push_str(&format!("<f>{}</f>", esc_text(formula)));
    if let Some(v) = visible_v(c, scrub) {
        out.push_str(&value_tag(v, c.t.as_deref(), scrub));
    }
    out.push_str("</c>");
    out
}

/// A removed formula: only its cached value stays, typed. `None` when there
/// is no value to keep.
pub(super) fn frozen(c: &Raw, ty: ValueType, scrub: &ScrubRules) -> Option<String> {
    if let Some(is) = visible_is(c, scrub) {
        return Some(format!(
            "{}{}</c>",
            open(c, Some("inlineStr")),
            scrub.markup(is)
        ));
    }
    Some(typed_value(c, ty, visible_v(c, scrub)?, scrub))
}

fn typed_value(c: &Raw, ty: ValueType, v: &str, scrub: &ScrubRules) -> String {
    let cell_type = match (ty, c.t.as_deref()) {
        (ValueType::Text, Some("e")) => Some("e"),
        (ValueType::Text, _) => return inline_text(c, v, scrub),
        (ValueType::Bool, _) => Some("b"),
        (ValueType::Number, _) => None,
    };
    format!("{}{}</c>", open(c, cell_type), value_tag(v, None, scrub))
}

fn inline_text(c: &Raw, v: &str, scrub: &ScrubRules) -> String {
    let text = esc_text(&scrub.text(v));
    let space = if text.trim() == text {
        ""
    } else {
        " xml:space=\"preserve\""
    };
    format!(
        "{}<is><t{space}>{text}</t></is></c>",
        open(c, Some("inlineStr"))
    )
}

#[cfg(test)]
mod tests;
