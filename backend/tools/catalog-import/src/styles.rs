//! `xl/styles.xml`: maps a cell style index (`s` attribute) to its solid fill colour.

use export_model::number_format::{NumberFormat, NumberFormats};
use quick_xml::events::Event;

use crate::xlsx::{XlsxError, attr, xe};

/// `fgColor` of a solid fill: `rgb` as written, `key` also names theme colours.
#[derive(Debug, Default, Clone)]
struct Fill {
    rgb: Option<String>,
    key: Option<String>,
}

/// Fill colour per `cellXfs` entry.
#[derive(Debug, Default)]
pub struct Styles {
    /// `xf_fill[style]` = the xf's solid fill, if any.
    xf_fill: Vec<Option<Fill>>,
    number_formats: NumberFormats,
}

/// What the `<fills>` / `<cellXfs>` scan has seen so far.
#[derive(Default)]
struct Scan {
    fills: Vec<Option<Fill>>,
    xf_fill_ids: Vec<usize>,
    in_fills: bool,
    in_xfs: bool,
}

impl Scan {
    fn start(&mut self, e: &quick_xml::events::BytesStart<'_>) -> Result<(), XlsxError> {
        match e.local_name().as_ref() {
            "fills" => self.in_fills = true,
            "cellXfs" => self.in_xfs = true,
            "xf" if self.in_xfs => {
                let id = attr(e, "fillId")?.and_then(|v| v.parse().ok());
                self.xf_fill_ids.push(id.unwrap_or(0));
            }
            name if self.in_fills => self.fill_part(name, e)?,
            _ => {}
        }
        Ok(())
    }

    /// A tag inside `<fills>`.
    fn fill_part(
        &mut self,
        name: &str,
        e: &quick_xml::events::BytesStart<'_>,
    ) -> Result<(), XlsxError> {
        match name {
            "fill" => self.fills.push(None),
            "patternFill" => self.solid(e)?,
            "fgColor" => self.foreground(e)?,
            _ => {}
        }
        Ok(())
    }

    /// `<patternFill>`: a solid one starts a fill whose `fgColor` follows.
    fn solid(&mut self, e: &quick_xml::events::BytesStart<'_>) -> Result<(), XlsxError> {
        if attr(e, "patternType")?.as_deref() == Some("solid")
            && let Some(last) = self.fills.last_mut()
        {
            *last = Some(Fill::default());
        }
        Ok(())
    }

    /// `<fgColor>` of the solid fill being read.
    fn foreground(&mut self, e: &quick_xml::events::BytesStart<'_>) -> Result<(), XlsxError> {
        if let Some(Some(fill)) = self.fills.last_mut() {
            fill.rgb = attr(e, "rgb")?;
            fill.key = fill_key(e, fill.rgb.clone())?;
        }
        Ok(())
    }

    fn end(&mut self, name: &str) {
        match name {
            "fills" => self.in_fills = false,
            "cellXfs" => self.in_xfs = false,
            _ => {}
        }
    }
}

impl Styles {
    /// Parses only `<fills>` and `<cellXfs>` (the part is small).
    pub fn parse(xml: &str) -> Result<Self, XlsxError> {
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut scan = Scan::default();
        loop {
            match reader.read_event().map_err(xe)? {
                Event::Start(e) | Event::Empty(e) => scan.start(&e)?,
                Event::End(e) => scan.end(e.local_name().as_ref()),
                Event::Eof => break,
                _ => {}
            }
        }
        let Scan {
            fills, xf_fill_ids, ..
        } = scan;
        let xf_fill = xf_fill_ids
            .into_iter()
            .map(|id| fills.get(id).cloned().flatten())
            .collect();
        let number_formats = NumberFormats::parse(xml).map_err(XlsxError::Xml)?;
        Ok(Self {
            xf_fill,
            number_formats,
        })
    }

    pub fn number_format(&self, style: u32) -> NumberFormat {
        self.number_formats.get(style)
    }

    #[must_use]
    pub fn fill_rgb(&self, style: u32) -> Option<String> {
        self.fill(style)?.rgb.clone()
    }

    /// Like [`Styles::fill_rgb`], but a theme colour is `"theme:<n>:<tint>"`
    /// (tint with two decimals), e.g. `"theme:0:-0.15"`.
    #[must_use]
    pub fn fill_key(&self, style: u32) -> Option<String> {
        self.fill(style)?.key.clone()
    }

    /// Is `style` an index into `cellXfs`?
    #[must_use]
    pub fn knows(&self, style: u32) -> bool {
        usize::try_from(style).is_ok_and(|s| s < self.xf_fill.len())
    }

    fn fill(&self, style: u32) -> Option<&Fill> {
        self.xf_fill.get(usize::try_from(style).ok()?)?.as_ref()
    }
}

/// The key of a colour with no theme index: its rgb or, for an `indexed`/`auto`
/// colour that has none, a key so it is not read as "no fill".
fn colour_without_theme(
    e: &quick_xml::events::BytesStart<'_>,
    rgb: Option<String>,
) -> Result<Option<String>, XlsxError> {
    if rgb.is_some() {
        return Ok(rgb);
    }
    if let Some(i) = attr(e, "indexed")? {
        return Ok(Some(format!("indexed:{i}")));
    }
    if attr(e, "auto")?.is_some() {
        return Ok(Some("auto".to_owned()));
    }
    Ok(None)
}

fn fill_key(
    e: &quick_xml::events::BytesStart<'_>,
    rgb: Option<String>,
) -> Result<Option<String>, XlsxError> {
    let Some(theme) = attr(e, "theme")? else {
        return colour_without_theme(e, rgb);
    };
    let tint: f64 = attr(e, "tint")?.and_then(|t| t.parse().ok()).unwrap_or(0.0);
    let tint = format!("{tint:.2}");
    // A tint that rounds to nothing is no tint (`-0.001` is not `-0.00`).
    let tint = if tint == "-0.00" { "0.00" } else { &tint };
    Ok(Some(format!("theme:{theme}:{tint}")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // why: test code

    use super::Styles;

    fn key(fg: &str) -> Option<String> {
        let xml = format!(
            "<styleSheet><fills><fill><patternFill patternType=\"solid\">\
                {fg}</patternFill></fill></fills><cellXfs><xf fillId=\"0\"/></cellXfs>\
                </styleSheet>"
        );
        Styles::parse(&xml).unwrap().fill_key(0)
    }

    #[test]
    fn theme_tints_print_with_two_decimals_and_no_negative_zero() {
        let theme = |tint: &str| key(&format!(r#"<fgColor theme="0" tint="{tint}"/>"#));
        assert_eq!(
            theme("-0.14999847407452621").as_deref(),
            Some("theme:0:-0.15")
        );
        assert_eq!(theme("-0.001").as_deref(), Some("theme:0:0.00"));
        assert_eq!(theme("0.4").as_deref(), Some("theme:0:0.40"));
    }

    #[test]
    fn indexed_and_auto_colours_keep_a_key() {
        assert_eq!(
            key(r#"<fgColor indexed="64"/>"#).as_deref(),
            Some("indexed:64")
        );
        assert_eq!(key(r#"<fgColor auto="1"/>"#).as_deref(), Some("auto"));
        assert_eq!(
            key(r#"<fgColor rgb="FF00FF00"/>"#).as_deref(),
            Some("FF00FF00")
        );
    }

    const SOLID: &str =
        r#"<fill><patternFill patternType="solid"><fgColor rgb="FF00FF00"/></patternFill></fill>"#;
    /// A differential format: a fill that belongs to `<dxfs>`, not to `<fills>`.
    const DXF: &str = concat!(
        r#"<dxfs><dxf><fill><patternFill patternType="solid"><fgColor rgb="FFFF0000"/>"#,
        r#"</patternFill></fill></dxf></dxfs>"#,
    );

    /// The same without the `<fill>` wrapper: only the block flags tell it from `<fills>`.
    const BARE: &str = concat!(
        r#"<dxfs><dxf><patternFill patternType="solid"><fgColor rgb="FFFF0000"/>"#,
        r#"</patternFill></dxf></dxfs>"#,
    );

    fn sheet(before: &str, after: &str) -> Styles {
        let xml = format!(
            "<styleSheet>{before}<fills>{SOLID}</fills><cellXfs><xf fillId=\"0\"/>\
                </cellXfs>{after}</styleSheet>"
        );
        Styles::parse(&xml).unwrap()
    }

    #[test]
    fn fills_outside_the_fills_block_do_not_shift_or_recolour_cell_fills() {
        // Before `<fills>` a stray fill would take index 0.
        assert_eq!(sheet(DXF, "").fill_rgb(0).as_deref(), Some("FF00FF00"));
        // After it, a stray solid fill would repaint the last real one.
        assert_eq!(sheet("", DXF).fill_rgb(0).as_deref(), Some("FF00FF00"));
        assert_eq!(sheet("", DXF).fill_key(0).as_deref(), Some("FF00FF00"));
        assert_eq!(sheet("", BARE).fill_rgb(0).as_deref(), Some("FF00FF00"));
    }

    #[test]
    fn xf_entries_outside_cell_xfs_are_not_cell_styles() {
        let styles = sheet("", r#"<cellStyleXfs><xf fillId="0"/><xf/></cellStyleXfs>"#);
        assert!(styles.knows(0));
        assert!(!styles.knows(1));
    }
}
