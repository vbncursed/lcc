//! Excel cell number formats shared by catalog import and historical versions.

use std::collections::HashMap;

use quick_xml::events::{BytesStart, Event};
use serde::{Deserialize, Serialize};

/// Display units of a numeric field. Values remain in Excel's underlying units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumberFormat {
    Number,
    Percent,
    Unknown,
}

/// `cellXfs` style indices resolved to number formats.
#[derive(Debug, Default)]
pub struct NumberFormats(Vec<NumberFormat>);

impl NumberFormats {
    /// Parses the workbook's `styles.xml`.
    ///
    /// # Errors
    /// Returns an error for malformed XML or attributes.
    pub fn parse(xml: &str) -> Result<Self, String> {
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut parser = StyleParser::default();
        loop {
            let event = reader.read_event().map_err(|e| e.to_string())?;
            if matches!(event, Event::Eof) {
                break;
            }
            parser.read(event)?;
        }
        parser.finish()
    }

    /// Returns `Unknown` for an absent or invalid style index.
    #[must_use]
    pub fn get(&self, style: u32) -> NumberFormat {
        usize::try_from(style)
            .ok()
            .and_then(|i| self.0.get(i))
            .copied()
            .unwrap_or(NumberFormat::Unknown)
    }
}

#[derive(Default)]
struct StyleParser {
    formats: HashMap<u32, NumberFormat>,
    xfs: Vec<Option<u32>>,
    in_xfs: bool,
    closed: bool,
}

impl StyleParser {
    fn read(&mut self, event: Event<'_>) -> Result<(), String> {
        match event {
            Event::Start(e) | Event::Empty(e) => self.read_element(&e)?,
            Event::End(e) if e.local_name().as_ref() == "cellXfs" => self.in_xfs = false,
            Event::End(e) if e.local_name().as_ref() == "styleSheet" => self.closed = true,
            _ => {}
        }
        Ok(())
    }

    fn read_element(&mut self, e: &BytesStart<'_>) -> Result<(), String> {
        match e.local_name().as_ref() {
            "cellXfs" => self.in_xfs = true,
            "xf" if self.in_xfs => self.xfs.push(match attribute(e, "numFmtId")? {
                Some(id) => id.parse().ok(),
                None => Some(0),
            }),
            "numFmt" => read_custom(e, &mut self.formats)?,
            _ => {}
        }
        Ok(())
    }

    fn finish(self) -> Result<NumberFormats, String> {
        if !self.closed {
            return Err("styles.xml has no closing styleSheet".to_owned());
        }
        Ok(NumberFormats(
            self.xfs
                .into_iter()
                .map(|id| match id {
                    Some(9 | 10) => NumberFormat::Percent,
                    Some(id @ 164..) => self
                        .formats
                        .get(&id)
                        .copied()
                        .unwrap_or(NumberFormat::Unknown),
                    Some(_) => NumberFormat::Number,
                    None => NumberFormat::Unknown,
                })
                .collect(),
        ))
    }
}

fn attribute(e: &BytesStart<'_>, name: &str) -> Result<Option<String>, String> {
    for attr in e.attributes() {
        let attr = attr.map_err(|e| e.to_string())?;
        if attr.key.local_name().as_ref() == name {
            return attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|value| Some(value.into_owned()))
                .map_err(|e| e.to_string());
        }
    }
    Ok(None)
}

fn read_custom(e: &BytesStart<'_>, formats: &mut HashMap<u32, NumberFormat>) -> Result<(), String> {
    let id = attribute(e, "numFmtId")?.and_then(|s| s.parse::<u32>().ok());
    if let (Some(id), Some(code)) = (id, attribute(e, "formatCode")?) {
        formats.insert(id, custom_format(&code));
    }
    Ok(())
}

fn custom_format(code: &str) -> NumberFormat {
    let mut state = FormatState::default();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        if !state.read(c, &mut chars) {
            return NumberFormat::Unknown;
        }
    }
    state.finish()
}

#[derive(Default)]
struct FormatState {
    quoted: bool,
    bracketed: bool,
    percent: bool,
    section: u8,
    previous: Option<bool>,
}

impl FormatState {
    fn read(&mut self, c: char, chars: &mut std::str::Chars<'_>) -> bool {
        if self.quoted || self.bracketed {
            self.read_enclosed(c);
            return true;
        }
        match c {
            '"' => self.quoted = true,
            '[' => self.bracketed = true,
            '\\' | '_' | '*' => return chars.next().is_some(),
            '%' => self.percent = true,
            ';' => return self.next_section(),
            _ => {}
        }
        true
    }

    fn read_enclosed(&mut self, c: char) {
        if c == '"' && self.quoted {
            self.quoted = false;
        } else if c == ']' && self.bracketed {
            self.bracketed = false;
        }
    }

    fn next_section(&mut self) -> bool {
        if self.section >= 3 || self.previous.is_some_and(|p| p != self.percent) {
            return false;
        }
        self.previous = Some(self.percent);
        self.percent = false;
        self.section += 1;
        true
    }

    fn finish(&self) -> NumberFormat {
        if self.quoted
            || self.bracketed
            || (self.section < 3 && self.previous.is_some_and(|p| p != self.percent))
        {
            NumberFormat::Unknown
        } else if self.previous.unwrap_or(self.percent) {
            NumberFormat::Percent
        } else {
            NumberFormat::Number
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // why: test code
    use super::{NumberFormat as F, NumberFormats};

    #[test]
    fn custom_sections_must_agree_on_percent_units() {
        use super::custom_format;

        assert_eq!(custom_format("0%;0.00"), F::Unknown);
        assert_eq!(custom_format("[>=1]0%;0.00"), F::Unknown);
        assert_eq!(custom_format("0%;-0%;0%"), F::Percent);
        assert_eq!(custom_format("0.0;-0.0"), F::Number);
        assert_eq!(custom_format(r#"0%;[Red]0%;0%;"text;label"@"#), F::Percent);
        assert_eq!(custom_format(r"0.0\%;-0.0\%"), F::Number);
    }

    #[test]
    fn builtins_custom_percent_and_literal_percent() {
        let xml = r#"<styleSheet><numFmts>
          <numFmt numFmtId="164" formatCode="0.00%"/>
          <numFmt numFmtId="165" formatCode="0.00\%"/>
          <numFmt numFmtId="166" formatCode="0.00&amp;quot;%&amp;quot;"/>
          <numFmt numFmtId="167" formatCode="0.0&amp;quot;%"/>
          </numFmts><cellXfs><xf numFmtId="9"/><xf numFmtId="10"/>
          <xf numFmtId="164"/><xf numFmtId="165"/><xf numFmtId="166"/>
          <xf numFmtId="167"/><xf numFmtId="168"/><xf numFmtId="0"/><xf/>
          </cellXfs></styleSheet>"#
            .replace("&amp;quot;", "&quot;");
        let formats = NumberFormats::parse(&xml).unwrap();
        let expected = [
            F::Percent,
            F::Percent,
            F::Percent,
            F::Number,
            F::Number,
            F::Unknown,
            F::Unknown,
            F::Number,
            F::Number,
            F::Unknown,
        ];
        for (i, expected) in (0..).zip(expected) {
            assert_eq!(formats.get(i), expected);
        }
        assert!(NumberFormats::parse("<styleSheet><cellXfs>").is_err());
    }
}
