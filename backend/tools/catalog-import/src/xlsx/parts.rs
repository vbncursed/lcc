//! Readers of the small, non-sheet-data parts: shared strings, external-link
//! caches, merged ranges and data validations.

use std::path::Path;

use quick_xml::events::{BytesStart, Event};

use super::entry::{attr, open_entry, resolve_ref, scan, xml_reader};
use super::{ExternalCache, ExternalValue, ListValidation, MergeRange, XlsxError};

/// Merged ranges (`<mergeCell ref>`) of a sheet part.
pub(super) fn merged_ranges(path: &Path, part: &str) -> Result<Vec<MergeRange>, XlsxError> {
    let mut out = Vec::new();
    scan(
        xml_reader(open_entry(path, part)?),
        Some("worksheet"),
        |ev| {
            if let Event::Start(e) | Event::Empty(e) = ev
                && e.local_name().as_ref() == "mergeCell"
            {
                out.push(MergeRange::parse(&attr(&e, "ref")?.unwrap_or_default())?);
            }
            Ok(())
        },
    )?;
    Ok(out)
}

#[derive(Clone, Copy, Default)]
enum ValTarget {
    #[default]
    None,
    Formula,
    Sqref,
}

/// The validation being read: is it a list, its sqref, its formula.
type OpenValidation = (bool, String, String);

#[derive(Default)]
struct ValidationScan {
    out: Vec<ListValidation>,
    cur: Option<OpenValidation>,
    target: ValTarget,
}

impl ValidationScan {
    fn event(&mut self, ev: Event<'_>) -> Result<(), XlsxError> {
        match ev {
            Event::Start(e) => self.start(&e)?,
            Event::Text(t) => self.push(&t.xml10_content()),
            Event::GeneralRef(r) => self.push(&resolve_ref(&r)?),
            Event::End(e) => self.end(e.local_name().as_ref()),
            _ => {}
        }
        Ok(())
    }

    fn start(&mut self, e: &BytesStart<'_>) -> Result<(), XlsxError> {
        match e.local_name().as_ref() {
            "dataValidation" => {
                let is_list = attr(e, "type")?.as_deref() == Some("list");
                let sqref = attr(e, "sqref")?.unwrap_or_default();
                self.cur = Some((is_list, sqref, String::new()));
            }
            "formula1" | "f" if self.cur.is_some() => self.target = ValTarget::Formula,
            "sqref" if self.cur.is_some() => self.target = ValTarget::Sqref,
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, name: &str) {
        match name {
            "dataValidation" => {
                if let Some((true, sqref, formula)) = self.cur.take() {
                    self.out.push(ListValidation { sqref, formula });
                }
            }
            "formula1" | "f" | "sqref" => self.target = ValTarget::None,
            _ => {}
        }
    }

    fn push(&mut self, s: &str) {
        if let Some((_, sqref, formula)) = &mut self.cur {
            match self.target {
                ValTarget::Formula => formula.push_str(s),
                ValTarget::Sqref => sqref.push_str(s),
                ValTarget::None => {}
            }
        }
    }
}

/// `list` data validations (classic and `x14`) of a sheet part.
pub(super) fn list_validations(path: &Path, part: &str) -> Result<Vec<ListValidation>, XlsxError> {
    let mut state = ValidationScan::default();
    scan(
        xml_reader(open_entry(path, part)?),
        Some("worksheet"),
        |ev| state.event(ev),
    )?;
    Ok(state.out)
}

/// Reads the cell cache of one external link part into `out`.
pub(super) fn read_external_link(
    path: &Path,
    part: &str,
    book: usize,
    out: &mut ExternalCache,
) -> Result<(), XlsxError> {
    let mut link = LinkScan {
        book,
        out,
        sheet_names: Vec::new(),
        sheet: None,
        cell: None,
        text: None,
    };
    scan(xml_reader(open_entry(path, part)?), None, |ev| {
        link.event(ev)
    })
}

struct LinkScan<'a> {
    book: usize,
    out: &'a mut ExternalCache,
    sheet_names: Vec<String>,
    /// Lower-case name of the `<sheetData>` being read.
    sheet: Option<String>,
    /// Address and `t` attribute of the cell being read.
    cell: Option<(String, String)>,
    text: Option<String>,
}

impl LinkScan<'_> {
    fn event(&mut self, ev: Event<'_>) -> Result<(), XlsxError> {
        match ev {
            Event::Start(e) | Event::Empty(e) => self.start(&e)?,
            Event::Text(t) => self.push(&t.xml10_content()),
            Event::GeneralRef(r) if self.text.is_some() => self.push(&resolve_ref(&r)?),
            Event::End(e) if e.local_name().as_ref() == "cell" => self.finish_cell(),
            _ => {}
        }
        Ok(())
    }

    fn start(&mut self, e: &BytesStart<'_>) -> Result<(), XlsxError> {
        match e.local_name().as_ref() {
            "sheetName" => self.sheet_names.extend(attr(e, "val")?),
            "sheetData" => {
                self.sheet = attr(e, "sheetId")?
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| self.sheet_names.get(i))
                    .map(|n| n.to_lowercase());
            }
            "cell" => {
                self.cell =
                    attr(e, "r")?.map(|r| (r, attr(e, "t").ok().flatten().unwrap_or_default()));
                self.text = None;
            }
            "v" => self.text = Some(String::new()),
            _ => {}
        }
        Ok(())
    }

    fn push(&mut self, s: &str) {
        if let Some(text) = &mut self.text {
            text.push_str(s);
        }
    }

    fn finish_cell(&mut self) {
        if let (Some(sheet), Some((addr, ty)), Some(v)) =
            (&self.sheet, self.cell.take(), self.text.take())
        {
            let value = match ty.as_str() {
                "str" | "s" => ExternalValue::Text(v),
                "b" => ExternalValue::Bool(v.trim() == "1"),
                "e" => ExternalValue::Error(v),
                _ => ExternalValue::Number(v),
            };
            self.out
                .entry((self.book, sheet.clone()))
                .or_default()
                .insert(addr.to_ascii_uppercase(), value);
        }
    }
}

/// The shared strings (`<si>` texts, phonetic runs skipped) of the workbook.
pub(super) fn read_shared_strings(path: &Path, part: &str) -> Result<Vec<String>, XlsxError> {
    let mut sst = StringsScan::default();
    scan(xml_reader(open_entry(path, part)?), Some("sst"), |ev| {
        sst.event(ev)
    })?;
    Ok(sst.out)
}

#[derive(Default)]
struct StringsScan {
    out: Vec<String>,
    cur: Option<String>,
    in_t: bool,
    in_phonetic: bool,
}

impl StringsScan {
    fn event(&mut self, ev: Event<'_>) -> Result<(), XlsxError> {
        match ev {
            Event::Start(e) => self.start(e.local_name().as_ref()),
            Event::Empty(e) if e.local_name().as_ref() == "si" => self.out.push(String::new()),
            Event::Text(t) => self.push(&t.xml10_content()),
            Event::GeneralRef(r) if self.collecting() => self.push(&resolve_ref(&r)?),
            Event::End(e) => self.end(e.local_name().as_ref()),
            _ => {}
        }
        Ok(())
    }

    fn start(&mut self, name: &str) {
        match name {
            "si" => self.cur = Some(String::new()),
            "rPh" => self.in_phonetic = true,
            "t" => self.in_t = true,
            _ => {}
        }
    }

    fn collecting(&self) -> bool {
        self.in_t && !self.in_phonetic
    }

    /// Appends text of an open `<t>` (not a phonetic one) to the current string.
    fn push(&mut self, s: &str) {
        if !self.collecting() {
            return;
        }
        if let Some(cur) = &mut self.cur {
            cur.push_str(s);
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "si" => self.out.extend(self.cur.take()),
            "rPh" => self.in_phonetic = false,
            "t" => self.in_t = false,
            _ => {}
        }
    }
}
