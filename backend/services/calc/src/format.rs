//! Decimal text of result numbers.

/// Shortest decimal text that parses back to exactly `x`, never in exponent
/// form: `Display` for `f64` already prints the shortest round-trip digits
/// and expands the exponent (`1e21` -> `1000000000000000000000`).
///
/// `-0` prints as `0`. `x` must be finite (callers reject NaN and infinity).
#[must_use]
pub fn number_to_decimal_string(x: f64) -> String {
    if x == 0.0 {
        return "0".to_owned();
    }
    x.to_string()
}

/// Whole-number text of a result figure, rounded half away from zero as
/// Excel's `ROUND(x; 0)` does. Text that is not a finite number is returned
/// unchanged; `-0` prints as `0`.
#[must_use]
pub fn round_to_integer_string(text: &str) -> String {
    match text.parse::<f64>() {
        Ok(x) if x.is_finite() => number_to_decimal_string(x.round()),
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::round_to_integer_string as r;

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(r("51653.70590496334"), "51654");
        assert_eq!(r("51653.4"), "51653");
        assert_eq!(r("2.5"), "3");
        assert_eq!(r("-2.5"), "-3");
        assert_eq!(r("-36795.892275707636"), "-36796");
    }

    #[test]
    fn small_values_and_negative_zero_print_as_zero() {
        assert_eq!(r("0.4"), "0");
        assert_eq!(r("-0.4"), "0");
        assert_eq!(r("0"), "0");
    }

    #[test]
    fn large_values_never_use_exponent_form() {
        assert_eq!(r("1e21"), "1000000000000000000000");
    }

    #[test]
    fn non_numeric_text_is_left_alone() {
        assert_eq!(r("n/a"), "n/a");
        // Parseable as floats, but not finite numbers.
        for text in ["inf", "-inf", "infinity", "nan", "NaN"] {
            assert_eq!(r(text), text);
        }
    }
}
