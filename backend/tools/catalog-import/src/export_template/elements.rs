//! Worksheet elements rebuilt on their own: data validations, hyperlinks and
//! extension lists.

use super::ExportTemplateError;
use super::cell::Env;
use super::manifest::is_kept;
use super::refs::leaves_kept;
use super::validation::{ListResolver, Validation};
use super::xml::{Child, attr_value, attrs_of, split, text_of};

/// Every classic and `x14` validation among the worksheet's children.
fn collect_validations(children: &[Child<'_>]) -> Result<Vec<Validation>, ExportTemplateError> {
    let mut found = Vec::new();
    for c in children {
        match c.local() {
            "dataValidations" => {
                for dv in split(c.raw)?.children {
                    found.push(Validation::classic(dv.raw)?);
                }
            }
            "extLst" => found.extend(x14_validations(c.raw)?),
            _ => {}
        }
    }
    Ok(found)
}

/// The `x14` validations inside an `<extLst>`.
fn x14_validations(ext_lst: &str) -> Result<Vec<Validation>, ExportTemplateError> {
    let mut found = Vec::new();
    for ext in split(ext_lst)?.children {
        for group in split(ext.raw)?.children {
            if group.local() != "dataValidations" {
                continue;
            }
            for dv in split(group.raw)?.children {
                found.push(Validation::x14(dv.raw)?);
            }
        }
    }
    Ok(found)
}

/// The rebuilt `<dataValidations>`: the classic ones that survive plus the
/// converted `x14` ones; `None` if there is none.
pub(super) fn validations(
    env: &Env<'_>,
    children: &[Child<'_>],
    lists: &mut ListResolver<'_>,
    notes: &mut Vec<String>,
) -> Result<Option<String>, ExportTemplateError> {
    let found = collect_validations(children)?;
    let mut kept = Vec::new();
    for v in found {
        match v.cut(&env.cut, env.sheet) {
            Ok(v) => match lists.resolve(&v, env.names)? {
                Some(markup) => kept.push(markup),
                None => notes.push(format!(
                    "{}: a validation was dropped (its list or rule cannot be kept in the \
                    template)",
                    env.sheet
                )),
            },
            Err(why) => notes.push(format!("{}: {why}", env.sheet)),
        }
    }
    if kept.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "<dataValidations count=\"{}\">{}</dataValidations>",
        kept.len(),
        kept.concat()
    )))
}

/// Navigation links between the kept sheets; anything else is dropped.
pub(super) fn hyperlinks(env: &Env<'_>, raw: &str) -> Result<String, ExportTemplateError> {
    let doc = split(raw)?;
    let mut items = String::new();
    for h in &doc.children {
        if is_navigation(env.kept, h.raw)? {
            items.extend(env.cut.hyperlink(env.sheet, h.raw)?);
        }
    }
    Ok(if items.is_empty() {
        String::new()
    } else {
        format!("{}{items}{}", doc.head, doc.tail)
    })
}

/// A hyperlink to a place in a kept sheet (or on this one); external links and
/// links to removed sheets are not.
fn is_navigation(kept: &[&str], link: &str) -> Result<bool, ExportTemplateError> {
    let a = attrs_of(link)?;
    if attr_value(&a, "r:id").is_some() {
        return Ok(false);
    }
    let Some(loc) = attr_value(&a, "location") else {
        return Ok(false);
    };
    Ok(match location_sheet(loc) {
        Some(sheet) => is_kept(kept, &sheet),
        None => loc
            .split(':')
            .all(|part| xlcalc::addr::parse_a1(&part.replace('$', "")).is_some()),
    })
}

/// Sheet part of a hyperlink location (`'My sheet'!A1`, `Sheet!A1`).
fn location_sheet(loc: &str) -> Option<String> {
    if loc.starts_with('\'') {
        let chars: Vec<char> = loc.chars().collect();
        return Some(super::refs::read_quoted(&chars, 0).0);
    }
    loc.split_once('!').map(|(s, _)| s.to_owned())
}

/// True if any `<tag>` formula in `raw` is broken (`#REF!`) or names a sheet
/// outside `kept`.
pub(super) fn has_foreign_formula(
    raw: &str,
    tag: &str,
    kept: &[&str],
) -> Result<bool, ExportTemplateError> {
    let mut found = Vec::new();
    collect_formulas(raw, tag, &mut found)?;
    Ok(found.iter().any(|f| leaves_kept(f, kept)))
}

fn collect_formulas(
    raw: &str,
    tag: &str,
    out: &mut Vec<String>,
) -> Result<(), ExportTemplateError> {
    for c in split(raw)?.children {
        if c.local() == tag {
            out.push(text_of(c.raw)?);
        } else {
            collect_formulas(c.raw, tag, out)?;
        }
    }
    Ok(())
}

/// The sheet's `extLst` without the `x14` validations (converted above) and
/// without extensions whose formulas leave the three sheets.
pub(super) fn ext_list(raw: &str, kept: &[&str]) -> Result<String, ExportTemplateError> {
    let doc = split(raw)?;
    let mut items = String::new();
    for ext in &doc.children {
        if keeps_extension(ext.raw, kept)? {
            items.push_str(ext.raw);
        }
    }
    Ok(if items.is_empty() {
        String::new()
    } else {
        format!("{}{items}{}", doc.head, doc.tail)
    })
}

/// Is this `<ext>` neither a validation list nor a reader of other sheets?
fn keeps_extension(ext: &str, kept: &[&str]) -> Result<bool, ExportTemplateError> {
    Ok(!ext.contains("dataValidations")
        && !has_foreign_formula(ext, "f", kept)?
        && !has_foreign_formula(ext, "formula", kept)?)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // why: test code

    use super::ext_list;

    #[test]
    fn extensions_with_validations_or_foreign_formulas_are_dropped() {
        let kept = ["A", "B", "C"];
        let ext = |inner: &str| format!("<ext>{inner}</ext>");
        let all = format!(
            "<extLst>{}{}{}{}</extLst>",
            ext("<a/>"),
            ext("<f>Hidden!A1</f>"),
            ext("<formula>Hidden!A1</formula>"),
            ext("<dataValidations/>")
        );
        assert_eq!(
            ext_list(&all, &kept).unwrap(),
            format!("<extLst>{}</extLst>", ext("<a/>"))
        );
        let none = format!("<extLst>{}</extLst>", ext("<f>Hidden!A1</f>"));
        assert_eq!(ext_list(&none, &kept).unwrap(), "");
    }
}
