//! `xl/sharedStrings.xml`: parsed to raw `<si>` items and rebuilt with only
//! the strings the kept sheets use, renumbered in order of first use.

use std::collections::HashMap;

use super::ExportTemplateError;
use super::package::XML_DECL;
use export_model::ScrubRules;

use super::sanitize::ScrubMarkup;
use super::xml::{split, text_of};

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// The source table: the raw markup of every `<si>`.
#[derive(Debug, Default)]
pub(super) struct SharedStrings {
    items: Vec<String>,
}

impl SharedStrings {
    pub fn parse(xml: &str) -> Result<Self, ExportTemplateError> {
        let items = split(xml)?
            .children
            .iter()
            .filter(|c| c.local() == "si")
            .map(|c| c.raw.to_owned())
            .collect();
        Ok(Self { items })
    }
}

/// The new table under construction.
#[derive(Debug, Clone)]
pub(super) struct StringsBuilder<'a> {
    src: &'a SharedStrings,
    new_index: HashMap<usize, usize>,
    order: Vec<usize>,
    refs: usize,
}

impl<'a> StringsBuilder<'a> {
    pub fn new(src: &'a SharedStrings) -> Self {
        Self {
            src,
            new_index: HashMap::new(),
            order: Vec::new(),
            refs: 0,
        }
    }

    /// New index of the source string `old`; `None` if the source has no such string.
    pub fn index(&mut self, old: usize) -> Option<usize> {
        self.src.items.get(old)?;
        self.refs += 1;
        let next = self.order.len();
        let new = *self.new_index.entry(old).or_insert_with(|| {
            self.order.push(old);
            next
        });
        Some(new)
    }

    /// Plain text of the source string `old` (empty if there is none).
    pub fn plain(&self, old: usize) -> String {
        self.src
            .items
            .get(old)
            .and_then(|raw| text_of(raw).ok())
            .unwrap_or_default()
    }

    pub fn render(&self, scrub: &ScrubRules) -> String {
        let mut out = format!(
            "{XML_DECL}\n<sst xmlns=\"{MAIN_NS}\" count=\"{}\" uniqueCount=\"{}\">",
            self.refs,
            self.order.len()
        );
        for &old in &self.order {
            out.push_str(&scrub.markup(&self.src.items[old]));
        }
        out.push_str("</sst>");
        out
    }
}
