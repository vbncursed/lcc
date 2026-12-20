//! Zip entries and XML plumbing shared by the readers of one workbook.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesRef, BytesStart, Event};
use zip::{CompressionMethod, ZipArchive};

use super::{XlsxError, resolve_target, xe, xe_at};

/// Part targets of the workbook relationships.
#[derive(Default)]
pub(super) struct Rels {
    pub targets: HashMap<String, String>,
    pub shared: Option<String>,
    pub styles: Option<String>,
}

pub(super) fn parse_rels(xml: &str) -> Result<Rels, XlsxError> {
    let mut rels = Rels::default();
    for_each_start(xml, |e| {
        if e.local_name().as_ref() != "Relationship" {
            return Ok(());
        }
        let (id, target, ty) = (attr(e, "Id")?, attr(e, "Target")?, attr(e, "Type")?);
        if let (Some(id), Some(target)) = (id, target) {
            let full = resolve_target("xl/workbook.xml", &target);
            let ends = |suffix: &str| ty.as_deref().is_some_and(|t| t.ends_with(suffix));
            if ends("/sharedStrings") {
                rels.shared = Some(full.clone());
            }
            if ends("/styles") {
                rels.styles = Some(full.clone());
            }
            rels.targets.insert(id, full);
        }
        Ok(())
    })?;
    Ok(rels)
}

/// Sheets (name, part) and external-link parts.
pub(super) type SheetParts = (Vec<(String, String)>, Vec<String>);

/// The sheets (name, part) and external-link parts listed in `workbook.xml`.
pub(super) fn sheet_parts(
    workbook: &str,
    targets: &HashMap<String, String>,
) -> Result<SheetParts, XlsxError> {
    let mut sheets = Vec::new();
    let mut external_parts = Vec::new();
    for_each_start(workbook, |e| {
        match e.local_name().as_ref() {
            "sheet" => sheets.extend(sheet_part(e, targets)?),
            "externalReference" => external_parts.extend(external_part(e, targets)?),
            _ => {}
        }
        Ok(())
    })?;
    Ok((sheets, external_parts))
}

fn part_of(targets: &HashMap<String, String>, rid: &str) -> Result<String, XlsxError> {
    targets
        .get(rid)
        .cloned()
        .ok_or_else(|| XlsxError::MissingPart(format!("relationship {rid}")))
}

/// A `<sheet>` as (name, part); `None` if it lacks a name or an id.
fn sheet_part(
    e: &BytesStart<'_>,
    targets: &HashMap<String, String>,
) -> Result<Option<(String, String)>, XlsxError> {
    let (Some(name), Some(rid)) = (attr(e, "name")?, attr(e, "id")?) else {
        return Ok(None);
    };
    Ok(Some((name, part_of(targets, &rid)?)))
}

/// The part an `<externalReference>` points at; `None` if it has no id.
fn external_part(
    e: &BytesStart<'_>,
    targets: &HashMap<String, String>,
) -> Result<Option<String>, XlsxError> {
    attr(e, "id")?.map(|rid| part_of(targets, &rid)).transpose()
}

/// Runs `f` on every start/empty tag of a small XML document.
fn for_each_start(
    xml: &str,
    mut f: impl FnMut(&BytesStart<'_>) -> Result<(), XlsxError>,
) -> Result<(), XlsxError> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader
            .read_event()
            .map_err(|e| xe_at(e, reader.error_position()))?
        {
            Event::Start(e) | Event::Empty(e) => f(&e)?,
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}

pub(super) type XmlReader = Reader<BufReader<Box<dyn Read>>>;

pub(super) fn xml_reader(r: Box<dyn Read>) -> XmlReader {
    Reader::from_reader(BufReader::with_capacity(64 * 1024, r))
}

/// The next event of a streamed part; a failure names the byte position.
pub(super) fn next_event<'b, R: BufRead>(
    reader: &mut Reader<R>,
    buf: &'b mut Vec<u8>,
) -> Result<Event<'b>, XlsxError> {
    buf.clear();
    reader
        .read_event_into(buf)
        .map_err(|e| xe_at(e, reader.error_position()))
}

/// Feeds every event of a part to `on`. With `root`, a part that ends before
/// that closing tag was cut short and is an error.
pub(super) fn scan(
    mut reader: XmlReader,
    root: Option<&str>,
    mut on: impl FnMut(Event<'_>) -> Result<(), XlsxError>,
) -> Result<(), XlsxError> {
    let mut buf = Vec::new();
    let mut closed = false;
    loop {
        let ev = next_event(&mut reader, &mut buf)?;
        match &ev {
            Event::End(e) if root.is_some_and(|r| e.local_name().as_ref() == r) => closed = true,
            Event::Eof => {
                return root.map_or(Ok(()), |r| expect_closed(closed, r));
            }
            _ => {}
        }
        on(ev)?;
    }
}

/// A part that ended without its closing root tag was cut short.
pub(super) fn expect_closed(closed: bool, root: &str) -> Result<(), XlsxError> {
    if closed {
        Ok(())
    } else {
        Err(xe(format!("part ends before </{root}> (truncated)")))
    }
}

const NAMED_ENTITIES: [(&str, &str); 5] = [
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
];

pub(crate) fn resolve_ref(r: &BytesRef<'_>) -> Result<String, XlsxError> {
    if let Some(c) = r.resolve_char_ref().map_err(xe)? {
        return Ok(c.to_string());
    }
    entity_text(&r.xml10_content())
}

fn entity_text(name: &str) -> Result<String, XlsxError> {
    NAMED_ENTITIES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, text)| (*text).to_owned())
        .ok_or_else(|| xe(format!("unknown entity &{name};")))
}

pub(crate) fn attr(e: &BytesStart<'_>, local: &str) -> Result<Option<String>, XlsxError> {
    for a in e.attributes() {
        let a = a.map_err(xe)?;
        if a.key.local_name().as_ref() == local {
            return Ok(Some(
                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map_err(xe)?
                    .into_owned(),
            ));
        }
    }
    Ok(None)
}

/// Largest part read into memory whole (workbook, relationships, styles, shared strings).
const MAX_PART_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn read_part(path: &Path, name: &str) -> Result<String, XlsxError> {
    let mut s = String::new();
    open_entry(path, name)?
        .take(MAX_PART_BYTES + 1)
        .read_to_string(&mut s)?;
    if s.len() as u64 > MAX_PART_BYTES {
        return Err(xe(format!(
            "part {name} is larger than {MAX_PART_BYTES} bytes"
        )));
    }
    Ok(s)
}

/// A reader that checks the entry's size and CRC-32 once it has been read to
/// the end, so a corrupted or cut part is an error, not a shorter sheet.
struct Checked {
    inner: Box<dyn Read>,
    crc: flate2::Crc,
    expected: (u32, u64),
}

impl Read for Checked {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.crc.update(&buf[..n]);
        } else if !buf.is_empty() && (self.crc.sum(), u64::from(self.crc.amount())) != self.expected
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "zip entry checksum or size does not match (corrupted or truncated)",
            ));
        }
        Ok(n)
    }
}

/// Where the data of the entry `name` starts, its stored size, method and
/// the expected (CRC-32, size) of the unpacked data.
fn locate(
    archive: &mut ZipArchive<BufReader<File>>,
    name: &str,
) -> Result<(u64, u64, CompressionMethod, (u32, u64)), XlsxError> {
    let f = match archive.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => {
            return Err(XlsxError::MissingPart(name.to_owned()));
        }
        Err(e) => return Err(e.into()),
    };
    let start = f
        .data_start()
        .ok_or_else(|| XlsxError::MissingPart(name.to_owned()))?;
    Ok((
        start,
        f.compressed_size(),
        f.compression(),
        (f.crc32(), f.size()),
    ))
}

/// Opens a zip entry as a decompressing stream that owns its file handle
/// (so it can live inside an iterator). The stream verifies size and CRC-32 at
/// its end.
pub(super) fn open_entry(path: &Path, name: &str) -> Result<Box<dyn Read>, XlsxError> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    let (start, size, method, expected) = locate(&mut archive, name)?;
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let raw = BufReader::new(file.take(size));
    let inner: Box<dyn Read> = match method {
        CompressionMethod::Stored => Box::new(raw),
        CompressionMethod::Deflated => Box::new(flate2::bufread::DeflateDecoder::new(raw)),
        _ => return Err(XlsxError::Unsupported(name.to_owned())),
    };
    Ok(Box::new(Checked {
        inner,
        crc: flate2::Crc::new(),
        expected,
    }))
}

#[cfg(test)]
mod tests {
    // why: tests assert by panicking.
    #![allow(clippy::unwrap_used)]

    use quick_xml::Reader;
    use quick_xml::events::Event;

    use super::resolve_ref;

    /// Text of the first reference in `<a>{body}</a>`.
    fn first_ref(body: &str) -> Result<String, super::XlsxError> {
        let xml = format!("<a>{body}</a>");
        let mut reader = Reader::from_str(&xml);
        loop {
            match reader.read_event().unwrap() {
                Event::GeneralRef(r) => return resolve_ref(&r),
                Event::Eof => panic!("no reference in {body:?}"),
                _ => {}
            }
        }
    }

    #[test]
    fn references_resolve_to_their_text() {
        for (body, want) in [
            ("&amp;", "&"),
            ("&lt;", "<"),
            ("&gt;", ">"),
            ("&quot;", "\""),
            ("&apos;", "'"),
            ("&#65;", "A"),
            ("&#x42;", "B"),
        ] {
            assert_eq!(first_ref(body).unwrap(), want, "{body}");
        }
    }

    #[test]
    fn an_unknown_entity_is_an_error() {
        let err = first_ref("&nbsp;").unwrap_err().to_string();
        assert!(err.contains("unknown entity &nbsp;"), "{err}");
    }
}
