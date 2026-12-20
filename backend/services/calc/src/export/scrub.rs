//! Cleaning text in legacy template XML.

use quick_xml::{
    Reader, Writer,
    events::{BytesEnd, BytesText, Event},
};

use super::patch::{element, entity_text, is, xe};

type Res<T> = Result<T, String>;

/// Cleans text nodes in a legacy template without changing formula markup.
pub(super) fn scrub_text_nodes(xml: &[u8], rules: &export_model::ScrubRules) -> Res<Vec<u8>> {
    let mut reader = Reader::from_reader(xml);
    let mut writer = Writer::new(Vec::with_capacity(xml.len()));
    let mut buf = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buf).map_err(xe)?;
        match event {
            Event::Eof => break,
            Event::Start(ref e) if is(e, "si") || is(e, "is") => {
                let name = e.name().as_ref().to_owned();
                writer.write_event(event).map_err(xe)?;
                scrub_text_container(&mut reader, &mut writer, rules, &name)?;
            }
            _ => writer.write_event(event).map_err(xe)?,
        }
        buf.clear();
    }
    Ok(writer.into_inner())
}

fn scrub_text_container(
    reader: &mut Reader<&[u8]>,
    writer: &mut Writer<Vec<u8>>,
    rules: &export_model::ScrubRules,
    name: &str,
) -> Res<()> {
    let (original, combined) = read_container(reader, name)?;
    let clean = rules.text(&combined);
    if clean == combined {
        writer.get_mut().extend(original);
    } else {
        element(writer, "t", &clean, true)?;
    }
    writer
        .write_event(Event::End(BytesEnd::new(name)))
        .map_err(xe)
}

fn read_container(reader: &mut Reader<&[u8]>, name: &str) -> Res<(Vec<u8>, String)> {
    let mut original = Writer::new(Vec::new());
    let mut combined = String::new();
    let mut buf = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buf).map_err(xe)?;
        match event {
            Event::End(ref e) if e.name().as_ref() == name => break,
            Event::Eof => return Err("unterminated text container".into()),
            _ => copy_container_event(reader, &mut original, &mut combined, event)?,
        }
        buf.clear();
    }
    Ok((original.into_inner(), combined))
}

fn copy_container_event(
    reader: &mut Reader<&[u8]>,
    writer: &mut Writer<Vec<u8>>,
    combined: &mut String,
    event: Event<'_>,
) -> Res<()> {
    let is_text = matches!(&event, Event::Start(e) if is(e, "t"));
    writer.write_event(event).map_err(xe)?;
    if is_text {
        let text = read_text_node(reader)?;
        combined.push_str(&text);
        writer
            .write_event(Event::Text(BytesText::new(&text)))
            .map_err(xe)?;
        writer
            .write_event(Event::End(BytesEnd::new("t")))
            .map_err(xe)?;
    }
    Ok(())
}

fn read_text_node(reader: &mut Reader<&[u8]>) -> Res<String> {
    let mut text = String::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xe)? {
            Event::End(e) if e.name().as_ref() == "t" => return Ok(text),
            event => text.push_str(&text_value(event)?),
        }
        buf.clear();
    }
}

fn text_value(event: Event<'_>) -> Res<String> {
    match event {
        Event::Text(t) => Ok(t.xml10_content().into_owned()),
        Event::CData(t) => Ok(t.xml10_content().into_owned()),
        Event::GeneralRef(r) => entity_text(&r),
        _ => Err("invalid text node".into()),
    }
}
