//! Does a formula leave the kept sheets? Used for conditional formats and
//! validations, whose functions the evaluator's parser may not know.

use super::manifest::is_kept;

/// True if `formula` is broken (`#REF!`) or names a sheet outside `kept`.
pub(super) fn leaves_kept(formula: &str, kept: &[&str]) -> bool {
    if formula.contains("#REF!") {
        return true;
    }
    match xlcalc::referenced_sheets(formula) {
        Ok(sheets) => sheets.iter().any(|s| !is_kept(kept, s)),
        Err(_) => qualifiers(formula).iter().any(|s| !is_kept(kept, s)),
    }
}

/// The text between the quote at `chars[at]` and its closing quote (a doubled
/// quote stands for one), and the index after the closing quote.
pub(super) fn read_quoted(chars: &[char], at: usize) -> (String, usize) {
    let quote = chars[at];
    let mut text = String::new();
    let mut i = at + 1;
    while i < chars.len() {
        if chars[i] == quote {
            if chars.get(i + 1) != Some(&quote) {
                break;
            }
            i += 1;
        }
        text.push(chars[i]);
        i += 1;
    }
    (text, i + 1)
}

/// The identifier starting at `chars[at]` and the index after it.
fn read_word(chars: &[char], at: usize) -> (String, usize) {
    let len = chars[at..]
        .iter()
        .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        .count();
    (chars[at..at + len].iter().collect(), at + len)
}

/// Sheet names written before a `!` outside string literals.
fn qualifiers(formula: &str) -> Vec<String> {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            i = read_quoted(&chars, i).1;
        } else if c == '\'' || c.is_alphabetic() || c == '_' {
            let (name, next) = if c == '\'' {
                read_quoted(&chars, i)
            } else {
                read_word(&chars, i)
            };
            i = next;
            if chars.get(i) == Some(&'!') {
                out.push(name);
            }
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::qualifiers;

    #[test]
    fn qualifiers_skip_string_literals_and_unquote_names() {
        let got =
            qualifiers(r#"SUM(Data!A1, 'Sheet ''x'''!B2) & "Skip!" & "a""b" & other_1.x!C3 + D4"#);
        assert_eq!(got, ["Data", "Sheet 'x'", "other_1.x"]);
    }
}
