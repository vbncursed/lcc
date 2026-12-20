#![allow(clippy::unwrap_used)]

use xlcalc::substitute_names;

fn lookup(name: &str) -> Option<String> {
    match name {
        "Диаметр" => Some("'2. Модель'!$C$26".to_owned()),
        "Rate" => Some("Нормативы!$B$4".to_owned()),
        _ => None,
    }
}

fn sub(f: &str) -> String {
    substitute_names(f, &lookup).unwrap()
}

#[test]
fn substitute_names_skips_strings_and_sheet_names() {
    assert_eq!(sub("Диаметр*2"), "'2. Модель'!$C$26*2");
    assert_eq!(sub("\"Диаметр\"&Rate"), "\"Диаметр\"&Нормативы!$B$4");
    assert_eq!(sub("\"a\"\"Rate\"&Rate"), "\"a\"\"Rate\"&Нормативы!$B$4");
    assert_eq!(sub("'Rate'!A1+Rate"), "'Rate'!A1+Нормативы!$B$4");
    assert_eq!(sub("Rate!A1"), "Rate!A1");
    assert_eq!(sub("IF(Диаметр=B5,1,0)"), "IF('2. Модель'!$C$26=B5,1,0)");
}

#[test]
fn substitute_names_leaves_functions_and_cell_refs() {
    let f = "SUM(A1:B2,$C$3)+TRUE+false+F:F+ROUND(D4,1)+Sheet1!A1+$A:$A+1:1";
    assert_eq!(sub(f), f);
    // A function name that is also a defined name stays a function.
    let l = |n: &str| (n == "SUM").then(|| "X!$A$1".to_owned());
    assert_eq!(substitute_names("SUM(1)+SUM", &l).unwrap(), "SUM(1)+X!$A$1");
}

#[test]
fn substitute_names_pins_neighbour_rules() {
    assert_eq!(sub("#ref!+Rate"), "#ref!+Нормативы!$B$4");
    assert_eq!(sub("1.5E3*Rate"), "1.5E3*Нормативы!$B$4");
    assert_eq!(sub("Rate (1)"), "Rate (1)");
    assert_eq!(sub("Rate !A1"), "Rate !A1");
    assert_eq!(sub("Sheet!Rate"), "Sheet!Rate");
    assert_eq!(sub("AB:Rate"), "AB:Нормативы!$B$4");
    assert_eq!(sub("Rate:Rate"), "Нормативы!$B$4:Нормативы!$B$4");
    assert_eq!(sub("# Rate"), "# Нормативы!$B$4");
}

#[test]
fn unknown_identifier_is_left_for_the_parser() {
    let seen = std::cell::RefCell::new(Vec::new());
    let l = |n: &str| {
        seen.borrow_mut().push(n.to_owned());
        lookup(n)
    };
    let out = substitute_names("Неизвестно+Rate", &l).unwrap();
    assert_eq!(out, "Неизвестно+Нормативы!$B$4");
    assert_eq!(*seen.borrow(), ["Неизвестно", "Rate"]);
    assert!(xlcalc::parse(&out).is_err());
}

#[test]
fn unterminated_literal_is_a_syntax_error() {
    assert!(substitute_names("\"abc", &lookup).is_err());
    assert!(substitute_names("'abc", &lookup).is_err());
}

#[test]
fn referenced_sheets_lists_qualified_sheets_once() {
    let f = "SUM('Вариативность СМ'!$I$8:$I$9)+Нормативы!B2+A1+IF(Нормативы!C3,'Вариативность \
    СМ'!A1,2)";
    assert_eq!(
        xlcalc::referenced_sheets(f).unwrap(),
        ["Вариативность СМ", "Нормативы"]
    );
    // sheet names are case-insensitive: the first spelling is kept
    assert_eq!(
        xlcalc::referenced_sheets("data!A1+Data!B1+DATA!C1").unwrap(),
        ["data"]
    );
    assert_eq!(xlcalc::referenced_sheets("A1+B2").unwrap().len(), 0);
    assert!(xlcalc::referenced_sheets("SUM(").is_err());
}

#[test]
fn has_references_tells_formulas_with_cell_refs_from_literal_ones() {
    assert!(xlcalc::has_references("1896000*I234").unwrap());
    assert!(xlcalc::has_references("SUM(A1:B2)").unwrap());
    assert!(xlcalc::has_references("IF(1>2,\"a\",-C3)").unwrap());
    assert!(!xlcalc::has_references("1896000/100").unwrap());
    assert!(!xlcalc::has_references("\"a\"&\"b\"").unwrap());
    assert!(xlcalc::has_references("1+").is_err());
}
