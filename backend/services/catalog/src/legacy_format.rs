//! Recover display units from the immutable export template of a catalog version.

use std::collections::HashMap;

use export_model::{
    ExportTemplate,
    number_format::{NumberFormat, NumberFormats},
    template_row,
};
use quick_xml::events::{BytesStart, Event};
use serde_json::Value;

pub(crate) fn needs_recovery(schema: &Value) -> bool {
    schema
        .get("fields")
        .and_then(Value::as_array)
        .is_some_and(|fields| {
            fields
                .iter()
                .any(|field| field["kind"] == "number" && field.get("number_format").is_none())
        })
}

pub(crate) fn recover(schema: &mut Value, template: Option<&ExportTemplate>) {
    let data = template.and_then(read_formats);
    let Some(fields) = schema.get_mut("fields").and_then(Value::as_array_mut) else {
        return;
    };
    for field in fields {
        if field["kind"] != "number" || field.get("number_format").is_some() {
            continue;
        }
        let format = data
            .as_ref()
            .map_or(NumberFormat::Unknown, |data| data.field(field));
        if let Some(object) = field.as_object_mut() {
            object.insert("number_format".into(), serde_json::json!(format));
        }
    }
}

struct FormatData {
    formats: NumberFormats,
    cells: HashMap<String, u32>,
    deleted: export_model::DeletedRows,
}

impl FormatData {
    fn field(&self, field: &Value) -> NumberFormat {
        let Some(row) = field
            .get("row")
            .and_then(Value::as_u64)
            .and_then(|r| u32::try_from(r).ok())
        else {
            return NumberFormat::Unknown;
        };
        let mode = field.get("mode").and_then(Value::as_str).unwrap_or("");
        let Some(row) = (if mode == "series" {
            row.checked_add(1)
        } else {
            Some(row)
        })
        .and_then(|r| template_row(&self.deleted, r)) else {
            return NumberFormat::Unknown;
        };
        let cols: &[char] = match mode {
            "series" => &['C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L'],
            "override" => &['D'],
            "input" | "reference" => &['C'],
            _ => return NumberFormat::Unknown,
        };
        let mut formats = cols.iter().map(|col| {
            self.cells
                .get(&format!("{col}{row}"))
                .map_or(NumberFormat::Unknown, |style| self.formats.get(*style))
        });
        let first = formats.next().unwrap_or(NumberFormat::Unknown);
        if formats.all(|value| value == first) {
            first
        } else {
            NumberFormat::Unknown
        }
    }
}

fn read_formats(template: &ExportTemplate) -> Option<FormatData> {
    let sheet = template
        .manifest
        .sheets
        .iter()
        .find(|s| s.name == "2. Модель")?;
    let styles = std::str::from_utf8(template.parts.get("xl/styles.xml")?).ok()?;
    let xml = std::str::from_utf8(template.parts.get(&sheet.part_path)?).ok()?;
    Some(FormatData {
        formats: NumberFormats::parse(styles).ok()?,
        cells: read_cells(xml)?,
        deleted: sheet.deleted_rows.clone(),
    })
}

fn read_cells(xml: &str) -> Option<HashMap<String, u32>> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut cells = HashMap::new();
    let mut closed = false;
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "c" => {
                insert_cell(&mut cells, &e)?;
            }
            Event::End(e) if e.local_name().as_ref() == "worksheet" => closed = true,
            Event::Eof => break,
            _ => {}
        }
    }
    closed.then_some(cells)
}

fn insert_cell(cells: &mut HashMap<String, u32>, e: &BytesStart<'_>) -> Option<()> {
    let address = attribute(e, "r").ok()??;
    let style = attribute(e, "s")
        .ok()?
        .map_or(Some(0), |s| s.parse().ok())?;
    cells.insert(address, style).is_none().then_some(())
}

fn attribute(e: &BytesStart<'_>, name: &str) -> Result<Option<String>, ()> {
    for attr in e.attributes() {
        let attr = attr.map_err(|_| ())?;
        if attr.key.local_name().as_ref() == name {
            return Ok(Some(
                attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    .map_err(|_| ())?
                    .into_owned(),
            ));
        }
    }
    Ok(None)
}
