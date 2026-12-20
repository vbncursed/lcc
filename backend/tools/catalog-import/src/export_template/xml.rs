//! Small helpers over `quick-xml` for slicing a document into raw children.
//!
//! The template builder copies most of the markup untouched, so elements are
//! handed around as raw slices of the source text.

use std::fmt::Display;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::ExportTemplateError;
use crate::xlsx::resolve_ref;

pub(super) fn xe(e: impl Display) -> ExportTemplateError {
    crate::xlsx::xe(e).into()
}

/// One direct child element of a document root, as written in the source.
#[derive(Debug, Clone, Copy)]
pub(super) struct Child<'a> {
    /// Qualified element name (`x14:dataValidation`).
    pub name: &'a str,
    pub raw: &'a str,
}

impl Child<'_> {
    pub fn local(&self) -> &str {
        local(self.name)
    }
}

/// A document cut into its prolog + root start tag, direct children and root
/// end tag. A self-closed root is all `head`.
#[derive(Debug)]
pub(super) struct Doc<'a> {
    pub head: &'a str,
    pub children: Vec<Child<'a>>,
    pub tail: &'a str,
}

pub(super) fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

fn pos(r: &Reader<&[u8]>) -> usize {
    usize::try_from(r.buffer_position()).unwrap_or(usize::MAX)
}

fn name_of<'a>(src: &'a str, e: &BytesStart<'_>, start: usize) -> &'a str {
    // The element name follows the `<`; slice it from the source so it
    // borrows `src` rather than the event.
    let len = e.name().as_ref().len();
    src.get(start + 1..start + 1 + len).unwrap_or("")
}

/// Where the next `<` at or after `before` stands.
fn tag_start(src: &str, before: usize) -> usize {
    before + src[before..].find('<').unwrap_or(0)
}

/// How a document opens.
enum Root {
    /// The root element is open; its head ends at this offset.
    Open(usize),
    /// The root element is empty (`<a/>`).
    Empty,
}

/// Reads up to the root element; `None` if there is none.
fn find_root(r: &mut Reader<&[u8]>) -> Result<Option<Root>, ExportTemplateError> {
    loop {
        match r.read_event().map_err(xe)? {
            Event::Start(_) => return Ok(Some(Root::Open(pos(r)))),
            Event::Empty(_) => return Ok(Some(Root::Empty)),
            Event::End(_) | Event::Eof => return Ok(None),
            _ => {}
        }
    }
}

/// Cuts `src` into [`Doc`].
pub(super) fn split(src: &str) -> Result<Doc<'_>, ExportTemplateError> {
    let mut r = Reader::from_str(src);
    let head_end = match find_root(&mut r)? {
        Some(Root::Open(end)) => end,
        Some(Root::Empty) => {
            return Ok(Doc {
                head: src,
                children: Vec::new(),
                tail: "",
            });
        }
        None => return Err(xe("document has no root element")),
    };
    let (children, tail_start) = read_children(src, &mut r)?;
    Ok(Doc {
        head: &src[..head_end],
        children,
        tail: &src[tail_start.min(src.len())..],
    })
}

/// The child elements up to the root's closing tag, and where that tag starts.
fn read_children<'a>(
    src: &'a str,
    r: &mut Reader<&[u8]>,
) -> Result<(Vec<Child<'a>>, usize), ExportTemplateError> {
    let mut children = Vec::new();
    loop {
        let before = pos(r);
        match r.read_event().map_err(xe)? {
            Event::Start(e) => {
                let start = tag_start(src, before);
                let name = name_of(src, &e, start);
                r.read_to_end(e.name()).map_err(xe)?;
                children.push(Child {
                    name,
                    raw: &src[start..pos(r)],
                });
            }
            Event::Empty(e) => {
                let start = tag_start(src, before);
                children.push(Child {
                    name: name_of(src, &e, start),
                    raw: &src[start..pos(r)],
                });
            }
            Event::End(_) => return Ok((children, tag_start(src, before))),
            Event::Eof => return Ok((children, src.len())),
            _ => {}
        }
    }
}

/// Attributes of the first element of `raw`, unescaped, in document order.
pub(super) fn attrs_of(raw: &str) -> Result<Vec<(String, String)>, ExportTemplateError> {
    let mut r = Reader::from_str(raw);
    loop {
        match r.read_event().map_err(xe)? {
            Event::Start(e) | Event::Empty(e) => return collect_attrs(&e),
            Event::Eof => return Err(xe("no element")),
            _ => {}
        }
    }
}

fn collect_attrs(e: &BytesStart<'_>) -> Result<Vec<(String, String)>, ExportTemplateError> {
    let mut out = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(xe)?;
        let value = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(xe)?
            .into_owned();
        out.push((a.key.as_ref().to_owned(), value));
    }
    Ok(out)
}

pub(super) fn attr_value<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// Concatenated, unescaped text content of the first element of `raw`.
pub(super) fn text_of(raw: &str) -> Result<String, ExportTemplateError> {
    let mut r = Reader::from_str(raw);
    let mut out = String::new();
    loop {
        match r.read_event().map_err(xe)? {
            Event::Text(t) => out.push_str(&t.xml10_content()),
            Event::CData(t) => out.push_str(&t.xml10_content()),
            Event::GeneralRef(g) => out.push_str(&resolve_ref(&g).map_err(xe)?),
            Event::Eof => return Ok(out),
            _ => {}
        }
    }
}

/// Escapes an attribute value.
pub(super) fn esc(s: &str) -> String {
    esc_text(s).replace('"', "&quot;")
}

/// Escapes element text (quotes may stay as they are).
pub(super) fn esc_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// `<name a="b" ...>` (or `/>`).
pub(super) fn tag(name: &str, attrs: &[(String, String)], empty: bool) -> String {
    let mut out = format!("<{name}");
    for (k, v) in attrs {
        out.push_str(&format!(" {k}=\"{}\"", esc(v)));
    }
    out.push_str(if empty { "/>" } else { ">" });
    out
}

/// `raw` with the attributes of its first tag edited.
pub(super) fn edit_start(
    raw: &str,
    edit: impl FnOnce(&mut Vec<(String, String)>),
) -> Result<String, ExportTemplateError> {
    let mut r = Reader::from_str(raw);
    loop {
        let before = pos(&r);
        match r.read_event().map_err(xe)? {
            ev @ (Event::Start(_) | Event::Empty(_)) => {
                let empty = matches!(ev, Event::Empty(_));
                let (Event::Start(e) | Event::Empty(e)) = &ev else {
                    continue;
                };
                let name = e.name().as_ref().to_owned();
                let mut attrs = collect_attrs(e)?;
                edit(&mut attrs);
                let lead = &raw[..before];
                return Ok(format!(
                    "{lead}{}{}",
                    tag(&name, &attrs, empty),
                    &raw[pos(&r)..]
                ));
            }
            Event::Eof => return Err(xe("no element")),
            _ => {}
        }
    }
}
