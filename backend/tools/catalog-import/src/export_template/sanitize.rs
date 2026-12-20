//! Removal of internal addresses, paths and metadata from markup.

use export_model::ScrubRules;

use super::ExportTemplateError;
use super::xml::{esc, esc_text, split};

/// Fixed document timestamp: the template must be byte-for-byte reproducible.
const STAMP: &str = "2026-01-01T00:00:00Z";

/// Scrub rules applied to XML fragments.
pub(super) trait ScrubMarkup {
    fn markup(&self, raw: &str) -> String;
    fn clean_drawing(&self, xml: &str) -> Result<String, ExportTemplateError>;
}

impl ScrubMarkup for ScrubRules {
    /// Scrubs the text nodes of a markup fragment; tags are copied verbatim.
    fn markup(&self, raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while !rest.is_empty() {
            let Some(lt) = rest.find('<') else {
                out.push_str(&node(self, rest));
                break;
            };
            out.push_str(&node(self, &rest[..lt]));
            let tail = &rest[lt..];
            let end = tail.find('>').map_or(tail.len(), |i| i + 1);
            out.push_str(&tail[..end]);
            rest = &tail[end..];
        }
        out
    }

    /// A drawing part without hidden shapes (the hidden OLE placeholder) and
    /// without addresses in alt texts.
    fn clean_drawing(&self, xml: &str) -> Result<String, ExportTemplateError> {
        let doc = split(xml)?;
        let mut out = String::from(doc.head);
        for c in &doc.children {
            if hidden_shape(c.raw) {
                continue;
            }
            out.push_str(&alt_text(self, c.raw));
        }
        out.push_str(doc.tail);
        Ok(out)
    }
}

/// The anchor's own shape properties (`<..:cNvPr ... hidden="1">`) say hidden;
/// a `hidden="1"` on some nested element does not count.
fn hidden_shape(anchor: &str) -> bool {
    anchor.split('<').any(|tag| {
        let tag = tag.split('>').next().unwrap_or("");
        let name = tag.split_whitespace().next().unwrap_or("");
        name.ends_with("cNvPr") && tag.contains("hidden=\"1\"")
    })
}

fn node(scrub: &ScrubRules, text: &str) -> String {
    let Ok(plain) = quick_xml::escape::unescape(text) else {
        return text.to_owned();
    };
    let clean = scrub.text(&plain);
    if clean == plain {
        text.to_owned()
    } else {
        esc_text(&clean)
    }
}

/// Scrubs `descr` and `title` (alt text) attributes: an attribute left
/// empty is dropped.
fn alt_text(scrub: &ScrubRules, raw: &str) -> String {
    let mut out = raw.to_owned();
    for key in [" descr=\"", " title=\""] {
        let mut from = 0;
        while let Some(i) = out[from..].find(key) {
            let start = from + i;
            let val_start = start + key.len();
            let Some(len) = out[val_start..].find('"') else {
                break;
            };
            let val_end = val_start + len;
            let plain = quick_xml::escape::unescape(&out[val_start..val_end]).map_or_else(
                |_| out[val_start..val_end].to_owned(),
                std::borrow::Cow::into_owned,
            );
            let clean = scrub.text(&plain);
            let replacement = if clean.is_empty() {
                String::new()
            } else {
                format!("{key}{}\"", esc(&clean))
            };
            out.replace_range(start..=val_end, &replacement);
            from = start + replacement.len();
        }
    }
    out
}

pub(super) fn core_properties() -> String {
    format!(
        concat!(
            "{decl}\n<cp:coreProperties ",
            "xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" ",
            "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
            "xmlns:dcterms=\"http://purl.org/dc/terms/\" ",
            "xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" ",
            "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
            "<dcterms:created xsi:type=\"dcterms:W3CDTF\">{stamp}</dcterms:created>",
            "<dcterms:modified xsi:type=\"dcterms:W3CDTF\">{stamp}</dcterms:modified>",
            "</cp:coreProperties>"
        ),
        decl = super::package::XML_DECL,
        stamp = STAMP
    )
}

pub(super) fn app_properties() -> String {
    format!(
        concat!(
            "{decl}\n<Properties ",
            "xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" ",
            "xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">",
            "<Application>Microsoft Excel</Application></Properties>"
        ),
        decl = super::package::XML_DECL
    )
}

#[cfg(test)]
mod tests {
    use super::hidden_shape;

    #[test]
    fn only_the_shape_properties_decide_hidden() {
        assert!(hidden_shape(
            r#"<a><xdr:sp><xdr:cNvPr id="1" hidden="1"/></xdr:sp></a>"#
        ));
        assert!(hidden_shape(r#"<a><p:cNvPr id="1" hidden="1"/></a>"#));
        assert!(!hidden_shape(
            r#"<a><xdr:cNvPr id="1" hidden="0"/><x:ext hidden="1"/></a>"#
        ));
    }
}
