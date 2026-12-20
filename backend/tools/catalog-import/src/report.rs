//! Import report: everything the importer could not or did not resolve.

use std::fmt;

/// A formula that references an external workbook (`[n]...`). The cached
/// value is kept; resolving the reference is a later task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalRef {
    pub sheet: String,
    pub cell: String,
    pub formula: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    /// Cells whose formula points to an external workbook.
    pub external_refs: Vec<ExternalRef>,
    /// Other limitations worth knowing about (unresolved lists, etc.).
    pub notes: Vec<String>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "import report")?;
        writeln!(f, "external references: {}", self.external_refs.len())?;
        for r in &self.external_refs {
            writeln!(f, "  - {}!{}: ={}", r.sheet, r.cell, r.formula)?;
        }
        writeln!(f, "notes: {}", self.notes.len())?;
        for n in &self.notes {
            writeln!(f, "  - {n}")?;
        }
        Ok(())
    }
}

/// True if `formula` contains an external workbook reference like `[5]`
/// outside string literals.
#[must_use]
pub fn is_external(formula: &str) -> bool {
    let mut in_string = false;
    let mut prev = None;
    for (i, c) in formula.char_indices() {
        match c {
            '"' => in_string = !in_string,
            // A table name right before `[` makes it a structured column
            // (`Table1[2020]`), not a book number.
            '[' if !in_string && !prev.is_some_and(is_name_char) => {
                let tail = &formula[i + 1..];
                if let Some(j) = tail.find(']')
                    && j > 0
                    && tail[..j].bytes().all(|b| b.is_ascii_digit())
                {
                    return true;
                }
            }
            _ => {}
        }
        prev = Some(c);
    }
    false
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '.'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_report_lists_zero_counts() {
        assert_eq!(
            Report::default().to_string(),
            "import report\nexternal references: 0\nnotes: 0\n"
        );
    }

    #[test]
    fn report_lists_every_reference_and_note() {
        let r = Report {
            external_refs: vec![ExternalRef {
                sheet: "S".to_owned(),
                cell: "A1".to_owned(),
                formula: "[1]Лист1!$A$1".to_owned(),
            }],
            notes: vec!["first".to_owned(), "second".to_owned()],
        };
        assert_eq!(
            r.to_string(),
            "import report\nexternal references: 1\n  - S!A1: =[1]Лист1!$A$1\nnotes: 2\n  - \
            first\n  - second\n"
        );
    }

    #[test]
    fn external_references_are_found_outside_strings_only() {
        assert!(is_external("[5]Sheet!A1+1"));
        assert!(is_external("SUM(A1,[12]X!B2)"));
        assert!(!is_external("\"[5]\"&A1"));
        assert!(!is_external("A1+[x]"));
        assert!(!is_external("A1+[]"));
        assert!(!is_external("A1+[5"));
        assert!(!is_external("A1"));
    }

    #[test]
    fn structured_table_columns_are_not_external_books() {
        assert!(!is_external("SUM(Table1[2020])"));
        assert!(!is_external("Table_1.x[7]"));
        // A dot or an underscore right before the bracket belongs to the name too.
        assert!(!is_external("Table.[7]"));
        assert!(!is_external("Table_[7]"));
        assert!(is_external("'[5]Sheet'!A1+1"));
        assert!(is_external("A1+[5]Sheet!B2"));
    }
}
