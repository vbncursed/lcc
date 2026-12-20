//! Recover the independent public sentence of the supported G75 formula.

use xlcalc::{Expr, Func, parse};

/// Returns only a verified literal suffix, never formula text or cached data.
#[must_use]
pub fn literal(formula: &str, rules: &super::ScrubRules) -> Option<String> {
    let Expr::Call(Func::Concatenate, ref args) = parse(formula).ok()? else {
        return None;
    };
    if args.len() != 4
        || !same(&args[0], "Нормативы!$G$136")
        || args[1] != Expr::Text(": ".into())
        || !same(
            &args[2],
            "VLOOKUP('2. Модель'!$C$55,'БД САРЕХ Сталь'!$F$143:$AP$143,Нормативы!$K$136,0)",
        )
    {
        return None;
    }
    let Expr::Text(suffix) = &args[3] else {
        return None;
    };
    let text = suffix.trim_start_matches(['.', ' ']).trim();
    let lower = text.to_lowercase();
    if text.is_empty()
        || [
            "http:",
            "https:",
            ".local",
            "capex",
            "сарех",
            "нормативы",
            "\\\\",
        ]
        .iter()
        .any(|bad| lower.contains(bad))
        || rules
            .removed_sheets
            .iter()
            .any(|name| lower.contains(&name.to_lowercase()))
        || rules.text(text) != text
    {
        return None;
    }
    Some(text.to_owned())
}

fn same(expr: &Expr, expected: &str) -> bool {
    parse(expected).ok().as_ref() == Some(expr)
}
