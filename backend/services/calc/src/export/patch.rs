//! Streaming rewrite of one sheet part: only the planned `<c>` elements
//! change, everything else is copied event by event.

use std::collections::HashSet;

use quick_xml::{
    Reader, Writer,
    events::{BytesEnd, BytesRef, BytesStart, BytesText, Event},
};
use xlcalc::addr::{index_to_col, parse_a1};

use super::cells::{CellOut, Plan, Written};
use crate::format::number_to_decimal_string;

/// The rewritten part and the text of every `<f>` that remains in it.
pub(super) struct Patched {
    pub xml: Vec<u8>,
    pub formulas: Vec<String>,
}

type Res<T> = Result<T, String>;

pub(super) fn xe(e: impl std::fmt::Display) -> String {
    format!("xml: {e}")
}

pub(super) fn is(e: &BytesStart<'_>, name: &str) -> bool {
    e.name().as_ref() == name
}

/// The text a `&…;` reference stands for.
pub(super) fn entity_text(r: &BytesRef<'_>) -> Res<String> {
    if let Some(c) = r.resolve_char_ref().map_err(xe)? {
        return Ok(c.to_string());
    }
    let name = r.xml10_content();
    named_entity(&name)
        .map(str::to_owned)
        .ok_or_else(|| format!("unknown entity &{name};"))
}

fn named_entity(name: &str) -> Option<&'static str> {
    const ENTITIES: [(&str, &str); 5] = [
        ("amp", "&"),
        ("lt", "<"),
        ("gt", ">"),
        ("quot", "\""),
        ("apos", "'"),
    ];
    ENTITIES.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// Text of a formula from its events (between `<f>` and `</f>`).
fn formula_text(events: &[Event<'static>]) -> Res<String> {
    let mut out = String::new();
    for ev in events {
        match ev {
            Event::Text(t) => out.push_str(&t.xml10_content()),
            Event::CData(t) => out.push_str(&t.xml10_content()),
            Event::GeneralRef(r) => out.push_str(&entity_text(r)?),
            _ => {}
        }
    }
    Ok(out)
}

fn cell_pos(e: &BytesStart<'_>) -> Res<Option<(u32, u32)>> {
    for a in e.attributes() {
        let a = a.map_err(xe)?;
        if a.key.as_ref() == "r" {
            let v = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(xe)?;
            return Ok(parse_a1(&v));
        }
    }
    Ok(None)
}

/// Rewrites `xml` according to `plan`.
pub(super) fn rewrite(xml: &[u8], plan: &Plan) -> Res<Patched> {
    let mut reader = Reader::from_reader(xml);
    let mut patch = Patch {
        plan,
        writer: Writer::new(Vec::with_capacity(xml.len() + 4096)),
        formulas: Vec::new(),
        done: HashSet::new(),
        open_f: None,
    };
    let mut buf = Vec::new();
    loop {
        let ev = reader.read_event_into(&mut buf).map_err(xe)?;
        if matches!(ev, Event::Eof) {
            break;
        }
        patch.event(&ev, &mut reader)?;
        buf.clear();
    }
    patch.finish()
}

/// State of one pass over a sheet part.
struct Patch<'p> {
    plan: &'p Plan,
    writer: Writer<Vec<u8>>,
    /// Text of every `<f>` that remains.
    formulas: Vec<String>,
    /// Planned cells already written.
    done: HashSet<(u32, u32)>,
    /// Events of the `<f>` being copied.
    open_f: Option<Vec<Event<'static>>>,
}

impl Patch<'_> {
    fn event(&mut self, ev: &Event<'_>, reader: &mut Reader<&[u8]>) -> Res<()> {
        match ev {
            Event::Start(e) | Event::Empty(e) if is(e, "c") => self.cell(ev, e, reader),
            Event::Start(e) if is(e, "f") => {
                self.open_f = Some(Vec::new());
                self.copy(ev)
            }
            Event::End(e) if e.name().as_ref() == "f" => {
                self.close_formula()?;
                self.copy(ev)
            }
            other => {
                if let Some(events) = self.open_f.as_mut() {
                    events.push(other.clone().into_owned());
                }
                self.copy(other)
            }
        }
    }

    /// `</f>`: records the text of the formula collected so far.
    fn close_formula(&mut self) -> Res<()> {
        if let Some(events) = self.open_f.take() {
            self.formulas.push(formula_text(&events)?);
        }
        Ok(())
    }

    fn copy(&mut self, ev: &Event<'_>) -> Res<()> {
        self.writer.write_event(ev.borrow()).map_err(xe)
    }

    /// A `<c>`: replaced if the plan has it, copied otherwise.
    fn cell(&mut self, ev: &Event<'_>, e: &BytesStart<'_>, reader: &mut Reader<&[u8]>) -> Res<()> {
        let pos = cell_pos(e)?;
        let plan = self.plan;
        let Some(out) = pos.and_then(|p| plan.get(&p)) else {
            return self.copy(ev);
        };
        let pos = pos.ok_or("cell without address")?;
        let inner = if matches!(ev, Event::Start(_)) {
            cell_children(reader)?
        } else {
            Vec::new()
        };
        let src = CellSrc {
            old: e,
            inner: &inner,
            pos,
        };
        emit_cell(&mut self.writer, &src, out, &mut self.formulas)?;
        self.done.insert(pos);
        Ok(())
    }

    fn finish(self) -> Res<Patched> {
        if let Some(missing) = self.plan.keys().find(|k| !self.done.contains(k)) {
            return Err(format!(
                "cell {}{} is missing in the template sheet",
                index_to_col(missing.0),
                missing.1
            ));
        }
        Ok(Patched {
            xml: self.writer.into_inner(),
            formulas: self.formulas,
        })
    }
}

/// The events between `<c>` and `</c>`.
fn cell_children(reader: &mut Reader<&[u8]>) -> Res<Vec<Event<'static>>> {
    let mut inner = Vec::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xe)? {
            Event::End(end) if end.name().as_ref() == "c" => return Ok(inner),
            Event::Eof => return Err("unexpected end of sheet".to_owned()),
            other => inner.push(other.into_owned()),
        }
        buf.clear();
    }
}

/// A cell as it stands in the template: its `<c>` tag, children and address.
struct CellSrc<'a> {
    old: &'a BytesStart<'a>,
    inner: &'a [Event<'static>],
    pos: (u32, u32),
}

/// The `<c>` tag of the replacement: same attributes except `t`, which follows the value.
fn cell_start(old: &BytesStart<'_>, out: &CellOut) -> Res<BytesStart<'static>> {
    let mut start = BytesStart::new("c");
    for a in old.attributes() {
        let a = a.map_err(xe)?;
        if a.key.as_ref() != "t" {
            start.push_attribute(a);
        }
    }
    let t = match (&out.value, out.keep_formula) {
        (Written::Text(_), true) => Some("str"),
        (Written::Text(_), false) => Some("inlineStr"),
        (Written::Bool(_), _) => Some("b"),
        _ => None,
    };
    if let Some(t) = t {
        start.push_attribute(("t", t));
    }
    Ok(start.into_owned())
}

/// The old `<f>…</f>` events that stay; records the formula text.
fn live_formula<'a>(src: &CellSrc<'a>, formulas: &mut Vec<String>) -> Res<&'a [Event<'static>]> {
    let (inner, pos) = (src.inner, src.pos);
    let from = inner
        .iter()
        .position(|e| matches!(e, Event::Start(s) if is(s, "f")))
        .ok_or_else(|| format!("live formula expected in {}{}", index_to_col(pos.0), pos.1))?;
    let to = inner[from..]
        .iter()
        .position(|e| matches!(e, Event::End(s) if s.name().as_ref() == "f"))
        .ok_or("unterminated formula")?
        + from;
    // Shared formulas must have been expanded by the importer (their
    // children are bare `<f t="shared" si=…/>`); a leftover would be
    // kept without text and never checked, so fail instead.
    let is_shared = |s: &quick_xml::events::BytesStart<'_>| {
        s.try_get_attribute("t")
            .ok()
            .flatten()
            .is_some_and(|a| a.value.as_ref() == "shared")
    };
    if matches!(&inner[from], Event::Start(s) if is_shared(s)) {
        return Err(format!(
            "shared formula left in {}{}",
            index_to_col(pos.0),
            pos.1
        ));
    }
    formulas.push(formula_text(&inner[from + 1..to])?);
    Ok(&inner[from..=to])
}

fn write_value(w: &mut Writer<Vec<u8>>, out: &CellOut) -> Res<()> {
    match &out.value {
        Written::Empty => Ok(()),
        Written::Number(n) => element(w, "v", &number_to_decimal_string(*n), false),
        Written::Bool(b) => element(w, "v", if *b { "1" } else { "0" }, false),
        Written::Text(s) if out.keep_formula => element(w, "v", s, false),
        Written::Text(s) => inline_text(w, s),
    }
}

/// `<is><t>…</t></is>`
fn inline_text(w: &mut Writer<Vec<u8>>, s: &str) -> Res<()> {
    w.write_event(Event::Start(BytesStart::new("is")))
        .map_err(xe)?;
    element(w, "t", s, true)?;
    w.write_event(Event::End(BytesEnd::new("is"))).map_err(xe)
}

/// Writes the replacement of one `<c>`: same attributes except `t`, the old
/// `<f>` when the formula stays, then the new value.
fn emit_cell(
    w: &mut Writer<Vec<u8>>,
    src: &CellSrc<'_>,
    out: &CellOut,
    formulas: &mut Vec<String>,
) -> Res<()> {
    let start = cell_start(src.old, out)?;
    let formula: &[Event<'static>] = if out.keep_formula {
        live_formula(src, formulas)?
    } else {
        &[]
    };
    if formula.is_empty() && out.value == Written::Empty {
        return w.write_event(Event::Empty(start)).map_err(xe);
    }
    w.write_event(Event::Start(start)).map_err(xe)?;
    for ev in formula {
        w.write_event(ev.borrow()).map_err(xe)?;
    }
    write_value(w, out)?;
    w.write_event(Event::End(BytesEnd::new("c"))).map_err(xe)
}

pub(super) fn element(w: &mut Writer<Vec<u8>>, name: &str, text: &str, preserve: bool) -> Res<()> {
    let mut start = BytesStart::new(name);
    if preserve {
        start.push_attribute(("xml:space", "preserve"));
    }
    w.write_event(Event::Start(start)).map_err(xe)?;
    if !text.is_empty() {
        w.write_event(Event::Text(BytesText::new(text)))
            .map_err(xe)?;
    }
    w.write_event(Event::End(BytesEnd::new(name))).map_err(xe)
}

#[cfg(test)]
mod tests {
    use super::named_entity;

    #[test]
    fn named_entities_resolve_and_unknown_ones_do_not() {
        let all: Vec<_> = ["amp", "lt", "gt", "quot", "apos"].map(named_entity).into();
        assert_eq!(
            all,
            [Some("&"), Some("<"), Some(">"), Some("\""), Some("'")]
        );
        assert_eq!(named_entity("nbsp"), None);
    }
}
