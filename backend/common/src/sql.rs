//! SQL text helpers.

/// LIKE pattern matching `needle` as a literal substring (`\`, `%` and `_`
/// escaped; pair with `ESCAPE '\'`).
#[must_use]
pub fn like_contains(needle: &str) -> String {
    let mut out = String::from("%");
    for c in needle.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

#[cfg(test)]
mod tests {
    use super::like_contains;

    #[test]
    fn wraps_plain_text() {
        assert_eq!(like_contains("abc"), "%abc%");
        assert_eq!(like_contains(""), "%%");
    }

    #[test]
    fn escapes_wildcards_and_backslash() {
        assert_eq!(like_contains(r"a%b_c\d"), r"%a\%b\_c\\d%");
    }

    #[test]
    fn keeps_non_ascii() {
        assert_eq!(like_contains("яя"), "%яя%");
    }
}
