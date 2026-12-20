//! Defence in depth: the finished package must not contain anything that
//! names internal infrastructure, a removed sheet or an external workbook.

use std::io::Read;

use export_model::ScrubRules;
use quick_xml::{Reader, events::Event};

/// One forbidden thing found in one part of the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub part: String,
    pub what: String,
}

/// Substrings that must not appear anywhere (UTF-8 or UTF-16LE).
const FORBIDDEN: [&str; 7] = [
    "gazprom-neft",
    ".local",
    "capex.",
    "NTCuser",
    "<definedName",
    "externalReference",
    "\\\\",
];

/// Words that are never allowed, in any case (not markup, not the UNC marker).
fn words() -> impl Iterator<Item = String> {
    FORBIDDEN
        .iter()
        .filter(|n| !n.starts_with('<') && **n != "\\\\")
        .map(|n| n.to_lowercase())
}

/// True if a user-supplied `text` (already scrubbed) holds something the
/// package scan would flag: a forbidden word in any case, or a removed sheet
/// name exactly (sheet names are ordinary words, so their case counts).
#[must_use]
pub(super) fn forbidden_text(text: &str, rules: &ScrubRules) -> bool {
    let lower = text.to_lowercase();
    words().any(|n| lower.contains(&n)) || rules.mentions_sheet(text)
}

/// The name as it appears in XML text: fully escaped, and without quotes.
fn xml_escaped(name: &str) -> [String; 2] {
    let amp = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    [amp.replace('\'', "&apos;").replace('"', "&quot;"), amp]
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    let Some((&first, rest)) = needle.split_first() else {
        return false;
    };
    let mut from = 0;
    while let Some(i) = hay[from..].iter().position(|&b| b == first) {
        let at = from + i;
        if hay.len() - at >= needle.len() && &hay[at + 1..at + needle.len()] == rest {
            return true;
        }
        from = at + 1;
    }
    false
}

/// Name, UTF-8 bytes, UTF-16LE bytes, ignore case.
type Needle = (String, Vec<u8>, Vec<u8>, bool);

fn utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// `\\host\` (a UNC path), looked for in the bytes as they are and in each
/// byte parity separately, which finds UTF-16 text.
fn has_unc(bytes: &[u8]) -> bool {
    fn plain(b: &[u8]) -> bool {
        let mut i = 0;
        while let Some(p) = b[i..].windows(2).position(|w| w == br"\\") {
            let host = i + p + 2;
            let len = b[host..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
                .count();
            if len > 0 && b.get(host + len) == Some(&b'\\') {
                return true;
            }
            i += p + 1;
        }
        false
    }
    let narrow = |skip: usize| -> Vec<u8> { bytes.iter().skip(skip).step_by(2).copied().collect() };
    plain(bytes) || plain(&narrow(0)) || plain(&narrow(1))
}

/// Does `b` hold `[n]`, the external-workbook index of a formula reference?
fn has_bracket_index(b: &[u8]) -> bool {
    b.iter()
        .enumerate()
        .filter(|(_, c)| **c == b'[')
        .any(|(i, _)| {
            let digits = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            digits > 0 && b.get(i + 1 + digits) == Some(&b']')
        })
}

/// `[digits]` inside the text of an `<f>` element: an external reference.
/// A part that does not parse counts as a finding (fail closed).
fn external_in_formulas(xml: &[u8]) -> bool {
    let mut reader = Reader::from_reader(xml);
    let mut in_f = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == "f" => in_f = true,
            Ok(Event::End(e)) if e.name().as_ref() == "f" => in_f = false,
            Ok(Event::Text(t)) if in_f => {
                if has_bracket_index(t.xml10_content().as_bytes()) {
                    return true;
                }
            }
            Ok(Event::Eof) => return false,
            Err(_) => return true,
            _ => {}
        }
    }
}

/// The text of the `tEXt`, `iTXt` and (inflated) `zTXt` chunks of a PNG,
/// where metadata lives; empty for other images. Pixel data is skipped.
fn png_text(data: &[u8]) -> Vec<u8> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    let mut out = Vec::new();
    let Some(mut rest) = data.strip_prefix(SIG) else {
        return out;
    };
    while rest.len() >= 12 {
        let len = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        let Some(payload) = rest.get(8..8 + len) else {
            break;
        };
        match &rest[4..8] {
            b"tEXt" | b"iTXt" => out.extend_from_slice(payload),
            b"zTXt" => {
                // keyword NUL method, then the zlib stream.
                if let Some(z) = payload
                    .iter()
                    .position(|&b| b == 0)
                    .and_then(|i| payload.get(i + 2..))
                {
                    // A bomb is capped at 1 MiB.
                    let _ = flate2::read::ZlibDecoder::new(z)
                        .take(1 << 20)
                        .read_to_end(&mut out);
                }
            }
            _ => {}
        }
        out.push(b'\n');
        rest = rest.get(12 + len..).unwrap_or(&[]);
    }
    out
}

/// Forbidden words and removed sheet names with their UTF-8 and UTF-16LE forms.
fn build_needles(rules: &ScrubRules) -> Vec<Needle> {
    // `<definedName` is markup: matched as is; the rest as lower-cased text,
    // plus the XML-escaped forms of the removed sheet names.
    // `fold`: matched ignoring case. Sheet names match exactly, also in
    // their XML-escaped form.
    let escaped = rules.removed_sheets.iter().flat_map(|n| xml_escaped(n));
    let exact = rules.removed_sheets.iter().cloned().chain(escaped);
    words()
        .chain(std::iter::once("<definedname".to_owned()))
        .map(|n| (n, true))
        .chain(exact.map(|n| (n, false)))
        .filter(|(n, _)| !n.is_empty())
        .map(|(n, fold)| {
            let (utf8, wide) = (n.as_bytes().to_vec(), utf16le(&n));
            if fold {
                (
                    n,
                    utf8.to_ascii_lowercase(),
                    wide.to_ascii_lowercase(),
                    true,
                )
            } else {
                (n, utf8, wide, false)
            }
        })
        .collect()
}

/// Scans every part of the zip `package`.
#[must_use]
pub fn scan_forbidden(package: &[u8], rules: &ScrubRules) -> Vec<Finding> {
    let mut zip = match zip::ZipArchive::new(std::io::Cursor::new(package)) {
        Ok(z) => z,
        Err(e) => {
            return vec![Finding {
                part: String::new(),
                what: format!("unreadable package: {e}"),
            }];
        }
    };
    let needles = build_needles(rules);
    let mut findings = Vec::new();
    for i in 0..zip.len() {
        let Ok(mut file) = zip.by_index(i) else {
            continue;
        };
        let part = file
            .name()
            .map_or_else(|_| format!("#{i}"), std::borrow::Cow::into_owned);
        let mut data = Vec::new();
        let whats = if file.read_to_end(&mut data).is_err() {
            vec!["unreadable part".to_owned()]
        } else {
            scan_part(&part, &data, &needles)
        };
        findings.extend(whats.into_iter().map(|what| Finding {
            part: part.clone(),
            what,
        }));
    }
    findings
}

/// What is wrong with one part (empty when nothing).
fn scan_part(part: &str, data: &[u8], needles: &[Needle]) -> Vec<String> {
    let mut whats = needle_hits(data, needles);
    // Compressed images are random bytes to a text pattern: `\\444\` occurs
    // in the pixels of the real logo by chance.
    let unc_scope = if is_image(part) {
        std::borrow::Cow::Owned(png_text(data))
    } else {
        std::borrow::Cow::Borrowed(data)
    };
    if has_unc(&unc_scope) {
        whats.push("contains a UNC path".to_owned());
    }
    if part.starts_with("xl/worksheets/") && external_in_formulas(data) {
        whats.push("formula with an external reference".to_owned());
    }
    whats
}

/// Forbidden words and sheet names found in `data`.
fn needle_hits(data: &[u8], needles: &[Needle]) -> Vec<String> {
    // Case-insensitive: Unicode folding for UTF-8 text, ASCII folding of
    // the raw bytes (which also folds UTF-16LE Latin) for anything else.
    let ascii = data.to_ascii_lowercase();
    let folded =
        std::str::from_utf8(data).map_or_else(|_| ascii.clone(), |t| t.to_lowercase().into_bytes());
    needles
        .iter()
        .filter(|(_, utf8, wide, fold)| {
            if *fold {
                contains(&folded, utf8) || contains(&ascii, utf8) || contains(&ascii, wide)
            } else {
                contains(data, utf8) || contains(data, wide)
            }
        })
        .map(|(name, ..)| format!("contains {name:?}"))
        .collect()
}

fn is_image(part: &str) -> bool {
    std::path::Path::new(part).extension().is_some_and(|e| {
        ["png", "jpg", "jpeg", "gif"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}
