//! `definedNames` of `xl/workbook.xml`.

use std::collections::HashMap;

use quick_xml::events::Event;

use crate::xlsx::{XlsxError, attr, resolve_ref, xe};

/// Defined names by scope.
#[derive(Debug, Default)]
pub struct DefinedNames {
    /// Workbook scope: name -> reference.
    pub global: HashMap<String, String>,
    /// Sheet scope (`localSheetId`, the 0-based sheet position): name -> reference.
    pub local: HashMap<usize, HashMap<String, String>>,
}

/// Names of both scopes. Broken (`#REF!`) definitions are dropped, so a later
/// valid definition of the same name wins; among valid ones of a scope the
/// first wins.
pub fn parse(xml: &str) -> Result<DefinedNames, XlsxError> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut out = DefinedNames::default();
    let mut cur: Option<OpenName> = None;
    loop {
        match reader.read_event().map_err(xe)? {
            Event::Eof => return Ok(out),
            ev => out.feed(&mut cur, &ev)?,
        }
    }
}

fn is_defined_name(local: &str) -> bool {
    local == "definedName"
}

/// An open `<definedName>`: its name and scope, no reference yet.
fn begin_name(e: &quick_xml::events::BytesStart<'_>) -> Result<OpenName, XlsxError> {
    let scope = attr(e, "localSheetId")?.and_then(|i| i.parse().ok());
    Ok((attr(e, "name")?.unwrap_or_default(), scope, String::new()))
}

/// Text inside the open definition goes to its reference; other events are ignored.
fn read_text(cur: &mut Option<OpenName>, ev: &Event<'_>) -> Result<(), XlsxError> {
    match ev {
        Event::Text(t) => push(cur, &t.xml10_content()),
        Event::GeneralRef(r) => push(cur, &resolve_ref(r)?),
        _ => {}
    }
    Ok(())
}

/// Name, scope and reference text of the `<definedName>` being read.
type OpenName = (String, Option<usize>, String);

fn push(cur: &mut Option<OpenName>, s: &str) {
    if let Some((_, _, reference)) = cur {
        reference.push_str(s);
    }
}

impl DefinedNames {
    /// One event of `<definedNames>`: a definition opens, collects text, closes.
    fn feed(&mut self, cur: &mut Option<OpenName>, ev: &Event<'_>) -> Result<(), XlsxError> {
        match ev {
            Event::Start(e) if is_defined_name(e.local_name().as_ref()) => {
                *cur = Some(begin_name(e)?);
            }
            Event::End(e) if is_defined_name(e.local_name().as_ref()) => self.add(cur.take()),
            other => read_text(cur, other)?,
        }
        Ok(())
    }

    /// Keeps a finished definition unless it is nameless or broken.
    fn add(&mut self, def: Option<OpenName>) {
        if let Some((name, scope, reference)) = def
            && !name.is_empty()
            && !reference.contains("#REF!")
        {
            let scope = match scope {
                Some(sheet) => self.local.entry(sheet).or_default(),
                None => &mut self.global,
            };
            scope.entry(name).or_insert(reference);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // why: test code

    use super::parse;

    #[test]
    fn a_definition_is_closed_by_its_own_end_tag_only() {
        let xml = concat!(
            r#"<workbook><definedNames><definedName name="n">Sheet1!$A$1<x>+1</x>"#,
            r#"+2</definedName></definedNames></workbook>"#,
        );
        let names = parse(xml).unwrap();
        assert_eq!(
            names.global.get("n").map(String::as_str),
            Some("Sheet1!$A$1+1+2")
        );
        assert_eq!(names.global.len(), 1);
    }

    #[test]
    fn entities_in_a_reference_are_resolved() {
        let xml =
            r#"<definedNames><definedName name="n">'A&amp;B'!$A$1</definedName></definedNames>"#;
        let names = parse(xml).unwrap();
        assert_eq!(
            names.global.get("n").map(String::as_str),
            Some("'A&B'!$A$1")
        );
    }
}
