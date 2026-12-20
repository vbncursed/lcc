//! Decoding of the stored parts: size caps, chunk order, safe paths.

use std::collections::BTreeMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

use super::{Chunks, MAX_PART_BYTES, MAX_TOTAL_BYTES, TableError, bad};

/// A part number; whole floats count (a protobuf `Struct` has only doubles).
pub(super) fn part_number(n: &Value) -> Option<u64> {
    n.as_u64().or_else(|| {
        let f = n.as_f64()?;
        // Whole and within 0..=u32::MAX, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        (f.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&f)).then_some(f as u64)
    })
}

/// A package path must stay inside the package.
pub(super) fn check_path(path: &str) -> Result<(), TableError> {
    if path.is_empty()
        || path.contains("..")
        || path.contains(['\\', '\0'])
        || path.starts_with('/')
    {
        return bad(format!("unsafe part path {path:?}"));
    }
    Ok(())
}

pub(super) fn decode_parts(chunks: &Chunks<'_>) -> Result<BTreeMap<String, Vec<u8>>, TableError> {
    let mut parts = BTreeMap::new();
    let mut total = 0usize;
    for (path, by_number) in chunks {
        let bytes = decode_part(path, by_number, total)?;
        total += bytes.len();
        if total > MAX_TOTAL_BYTES {
            return too_big_together();
        }
        parts.insert((*path).to_owned(), bytes);
    }
    Ok(parts)
}

fn too_big_together<T>() -> Result<T, TableError> {
    bad(format!(
        "parts larger than {MAX_TOTAL_BYTES} bytes together"
    ))
}

/// One part from its rows (a whole row or chunks 0..n); `total` is what the
/// parts before it already took, so the caps hold before anything is decoded.
fn decode_part(
    path: &str,
    by_number: &BTreeMap<Option<u64>, &str>,
    total: usize,
) -> Result<Vec<u8>, TableError> {
    let mut bytes = Vec::new();
    let whole = by_number.get(&None);
    if whole.is_some() && by_number.len() != 1 {
        return bad(format!("{path}: a whole row and part rows"));
    }
    for (expected, (n, b64)) in (0u64..).zip(by_number) {
        if whole.is_none() && *n != Some(expected) {
            return bad(format!("{path}: part {expected} is missing"));
        }
        check_caps(path, bytes.len() + total, b64.len() / 4 * 3, bytes.len())?;
        let raw = STANDARD
            .decode(b64)
            .map_err(|e| TableError(format!("{path}: {e}")))?;
        bytes.extend_from_slice(&raw);
    }
    if bytes.len() > MAX_PART_BYTES {
        return bad(format!("{path}: larger than {MAX_PART_BYTES} bytes"));
    }
    Ok(bytes)
}

/// Caps before a chunk is decoded: `bound` is an upper bound of its decoded
/// size (padding overcounts by <= 2), `taken` all bytes decoded so far and
/// `in_part` those of the current part.
fn check_caps(path: &str, taken: usize, bound: usize, in_part: usize) -> Result<(), TableError> {
    if in_part + bound > MAX_PART_BYTES + 2 {
        return bad(format!("{path}: larger than {MAX_PART_BYTES} bytes"));
    }
    if taken + bound > MAX_TOTAL_BYTES + 2 {
        return too_big_together();
    }
    Ok(())
}
