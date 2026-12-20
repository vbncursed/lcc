#![allow(clippy::unwrap_used, clippy::unnecessary_box_returns)]

use xlcalc::{
    Axis, BinOp, CellRefExpr, Corner, ExcelError, Expr, Func, ParseError, RangeExpr, RangeKind,
    UnOp, parse, to_formula,
};

const FIXTURES: &str = include_str!("fixtures/formulas.txt");

fn num(n: f64) -> Box<Expr> {
    Box::new(Expr::Number(n))
}

fn cell(col: u32, row: u32) -> CellRefExpr {
    CellRefExpr {
        sheet: None,
        col,
        row,
        col_abs: false,
        row_abs: false,
    }
}

#[test]
fn parses_numbers_strings_and_percent() {
    assert_eq!(parse("100%").unwrap(), Expr::Percent(num(100.0)));
    assert_eq!(parse("\"a\"\"b\"").unwrap(), Expr::Text("a\"b".into()));
    assert_eq!(parse("1.5E-2").unwrap(), Expr::Number(0.015));
    assert_eq!(parse("=  .5 ").unwrap(), Expr::Number(0.5));
    assert_eq!(parse("TRUE").unwrap(), Expr::Bool(true));
    assert_eq!(parse("false").unwrap(), Expr::Bool(false));
    assert_eq!(parse("TRUE()").unwrap(), Expr::Bool(true));
    assert_eq!(parse("1+false( )").unwrap(), parse("1+FALSE").unwrap());
    assert!(matches!(
        parse("TRUE(1)"),
        Err(ParseError::UnsupportedFunction(f)) if f == "TRUE"
    ));
    assert_eq!(parse("#N/A").unwrap(), Expr::Error(ExcelError::Na));
    assert_eq!(parse("#REF!").unwrap(), Expr::Error(ExcelError::Ref));
}

#[test]
fn parses_sheet_qualified_refs_with_quotes_and_cyrillic() {
    assert_eq!(
        parse("'3.1 Расчет САРЕХ ПАТ'!$A$5").unwrap(),
        Expr::Ref(CellRefExpr {
            sheet: Some("3.1 Расчет САРЕХ ПАТ".into()),
            col: 1,
            row: 5,
            col_abs: true,
            row_abs: true,
        })
    );
    let corner = |col, row| Corner {
        col,
        row,
        col_abs: true,
        row_abs: true,
    };
    assert_eq!(
        parse("Нормативы!$B$124:$K$137").unwrap(),
        Expr::Range(RangeExpr {
            sheet: Some("Нормативы".into()),
            kind: RangeKind::Cells {
                from: corner(2, 124),
                to: corner(11, 137)
            },
        })
    );
    assert_eq!(
        parse("'O''Brien'!A1").unwrap(),
        Expr::Ref(CellRefExpr {
            sheet: Some("O'Brien".into()),
            ..cell(1, 1)
        })
    );
}

#[test]
fn parses_whole_column_range() {
    let a = |index, abs| Axis { index, abs };
    assert_eq!(
        parse("'3.1 Расчет САРЕХ ПАТ'!F:F").unwrap(),
        Expr::Range(RangeExpr {
            sheet: Some("3.1 Расчет САРЕХ ПАТ".into()),
            kind: RangeKind::Columns {
                from: a(6, false),
                to: a(6, false)
            },
        })
    );
    assert_eq!(
        parse("$F:$G").unwrap(),
        Expr::Range(RangeExpr {
            sheet: None,
            kind: RangeKind::Columns {
                from: a(6, true),
                to: a(7, true)
            },
        })
    );
    assert_eq!(
        parse("$1:$3").unwrap(),
        Expr::Range(RangeExpr {
            sheet: None,
            kind: RangeKind::Rows {
                from: a(1, true),
                to: a(3, true)
            },
        })
    );
    assert_eq!(
        parse("1:1").unwrap(),
        Expr::Range(RangeExpr {
            sheet: None,
            kind: RangeKind::Rows {
                from: a(1, false),
                to: a(1, false)
            },
        })
    );
}

#[test]
fn operator_precedence_matches_excel() {
    // Unary minus binds tighter than ^: -2^2 = (-2)^2.
    assert_eq!(
        parse("-2^2").unwrap(),
        Expr::Binary(
            BinOp::Pow,
            Box::new(Expr::Unary(UnOp::Neg, num(2.0))),
            num(2.0)
        )
    );
    // 1+2*3&"x" = ((1+(2*3)) & "x")
    assert_eq!(
        parse("1+2*3&\"x\"").unwrap(),
        Expr::Binary(
            BinOp::Concat,
            Box::new(Expr::Binary(
                BinOp::Add,
                num(1.0),
                Box::new(Expr::Binary(BinOp::Mul, num(2.0), num(3.0)))
            )),
            Box::new(Expr::Text("x".into()))
        )
    );
    // 1<2=TRUE = ((1<2) = TRUE), comparisons are left-associative.
    assert_eq!(
        parse("1<2=TRUE").unwrap(),
        Expr::Binary(
            BinOp::Eq,
            Box::new(Expr::Binary(BinOp::Lt, num(1.0), num(2.0))),
            Box::new(Expr::Bool(true))
        )
    );
    // ^ is left-associative in Excel: 2^3^2 = (2^3)^2 = 64.
    assert_eq!(
        parse("2^3^2").unwrap(),
        Expr::Binary(
            BinOp::Pow,
            Box::new(Expr::Binary(BinOp::Pow, num(2.0), num(3.0))),
            num(2.0)
        )
    );
    // Percent binds tighter than ^ and *: 2*3%^2 = 2*((3%)^2).
    assert_eq!(
        parse("2*3%^2").unwrap(),
        Expr::Binary(
            BinOp::Mul,
            num(2.0),
            Box::new(Expr::Binary(
                BinOp::Pow,
                Box::new(Expr::Percent(num(3.0))),
                num(2.0)
            ))
        )
    );
    // Subtraction is left-associative.
    assert_eq!(
        parse("A1-B1-C1").unwrap(),
        Expr::Binary(
            BinOp::Sub,
            Box::new(Expr::Binary(
                BinOp::Sub,
                Box::new(Expr::Ref(cell(1, 1))),
                Box::new(Expr::Ref(cell(2, 1)))
            )),
            Box::new(Expr::Ref(cell(3, 1)))
        )
    );
}

#[test]
fn parses_calls_case_insensitively() {
    assert_eq!(
        parse("sum(A1, 2)").unwrap(),
        Expr::Call(Func::Sum, vec![Expr::Ref(cell(1, 1)), Expr::Number(2.0)])
    );
}

#[test]
fn parses_all_fixture_formulas() {
    let mut n = 0;
    for line in FIXTURES.lines().filter(|l| !l.trim().is_empty()) {
        parse(line).unwrap_or_else(|e| panic!("`{line}` failed: {e}"));
        n += 1;
    }
    assert!(n >= 80, "fixture too small: {n}");
}

#[test]
fn unsupported_function_is_a_parse_error() {
    for f in [
        "INDIRECT(A1)",
        "OFFSET(A1,1,1)",
        "NPV(0.1,A1:A3)",
        "TEXT(A1,\"0\")",
        "IFERROR(A1,0)",
    ] {
        let name = f.split('(').next().unwrap();
        assert_eq!(
            parse(f).unwrap_err(),
            ParseError::UnsupportedFunction(name.into()),
            "{f}"
        );
    }
}

#[test]
fn print_roundtrips_parse() {
    for line in FIXTURES.lines().filter(|l| !l.trim().is_empty()) {
        let e = parse(line).unwrap();
        let printed = to_formula(&e);
        assert_eq!(parse(&printed).unwrap(), e, "`{line}` -> `{printed}`");
    }
}

#[test]
fn print_is_canonical_with_minimal_parentheses() {
    let p = |s: &str| to_formula(&parse(s).unwrap());
    assert_eq!(p("(1+2)*3"), "(1+2)*3");
    assert_eq!(p("(1*2)+3"), "1*2+3");
    assert_eq!(p("1-(2-3)"), "1-(2-3)");
    assert_eq!(p("(1-2)-3"), "1-2-3");
    assert_eq!(p("2^(3^2)"), "2^(3^2)");
    assert_eq!(p("(2^3)^2"), "2^3^2");
    assert_eq!(p("-(5%)"), "-(5%)");
    assert_eq!(p("-5%"), "-5%");
    assert_eq!(p(" =sum( a1 , b2 ) "), "SUM(A1,B2)");
    assert_eq!(p("'Sheet1'!A1"), "Sheet1!A1");
    assert_eq!(p("'2. Модель'!$C$22"), "'2. Модель'!$C$22");
    assert_eq!(p("'O''Brien'!A1"), "'O''Brien'!A1");
    assert_eq!(p("\"a\"\"b\""), "\"a\"\"b\"");
    assert_eq!(p("1.5E-2"), "0.015");
}

#[test]
fn syntax_errors_carry_positions() {
    let pos = |s: &str| match parse(s).unwrap_err() {
        ParseError::Syntax { pos, .. } => pos,
        other @ (ParseError::UnsupportedFunction(_) | ParseError::Arity { .. }) => {
            panic!("{s}: {other:?}")
        }
    };
    assert_eq!(pos("(1+2"), 4); // missing `)` at end of input
    assert_eq!(pos("1+2)"), 3); // trailing garbage
    assert_eq!(pos("1 2"), 2); // intersection is unsupported
    assert_eq!(pos("A1 B1"), 3);
    assert_eq!(pos("SUM(A1,,B1)"), 7); // empty argument
    assert_eq!(pos("SUM(A1,)"), 7);
    assert_eq!(pos("SUM()"), 4);
    assert_eq!(pos("1+"), 2);
    assert_eq!(pos(""), 0);
    assert_eq!(pos("Foo"), 0); // bare identifier: names are resolved earlier
    assert_eq!(pos("1+Foo*2"), 2);
    assert_eq!(pos("\"abc"), 0); // unterminated string
    assert_eq!(pos("A1:5"), 3); // mismatched range ends
}

#[test]
fn rejects_unsupported_syntax() {
    for f in [
        "{1,2}",
        "A1,B1",
        "(A1,B1)",
        "Table1[Col]",
        "@A1",
        "Sheet1:Sheet2!A1",
        "#NULL!",
        "A1:B2:C3 D1",
        "XFE1",
        "A0",
        "1E999",
        "'x'A1",
    ] {
        assert!(
            matches!(parse(f), Err(ParseError::Syntax { .. })),
            "{f}: {:?}",
            parse(f)
        );
    }
}

/// Runs `f` on a thread with a small stack to prove recursion margin.
fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn long_flat_formula_over_limit_is_rejected() {
    on_small_stack(|| {
        for f in [
            format!("1{}", "+1".repeat(100_000)),
            format!("1{}", "%".repeat(100_000)),
            format!("{}1", "-".repeat(100_000)),
            format!("1{}", "+1".repeat(4096)), // 8193 characters
        ] {
            match parse(&f) {
                Err(ParseError::Syntax { why, .. }) => {
                    assert_eq!(why, "formula longer than 8192 characters");
                }
                other => panic!("expected Syntax error, got {:?}", other.map(|_| ())),
            }
        }
        // Exactly at the limit is accepted.
        assert!(parse(&format!("1{}", "+1".repeat(4095))).is_ok());
    });
}

#[test]
fn max_length_flat_chain_prints_and_translates_without_overflow() {
    on_small_stack(|| {
        let plus = format!("A1{}", "+A1".repeat(2730)); // 8192 chars
        let percent = format!("1{}", "%".repeat(8191));
        let pow = format!("1{}", "^1".repeat(4095));
        for f in [plus, percent, pow] {
            assert!(f.chars().count() <= 8192);
            let e = parse(&f).unwrap();
            assert_eq!(to_formula(&e), f);
            let shifted = xlcalc::translate(&f, 1, 1).unwrap();
            assert_eq!(shifted, f.replace("A1", "B2"));
            drop(e);
        }
        // Deep prefix chains are rejected by the nesting limit, not by a crash.
        let neg = format!("{}1", "-".repeat(8000));
        assert!(matches!(parse(&neg), Err(ParseError::Syntax { .. })));
    });
}

#[test]
fn negative_number_literal_prints_safely_in_pow() {
    let neg = |n: f64| Box::new(Expr::Number(n));
    let pow = Expr::Binary(BinOp::Pow, neg(-2.0), neg(2.0));
    assert_eq!(to_formula(&pow), "(-2)^2");
    let pct = Expr::Percent(neg(-5.0));
    assert_eq!(to_formula(&pct), "(-5)%");
    let zero = Expr::Binary(BinOp::Add, neg(-0.0), neg(1.0));
    assert_eq!(to_formula(&zero), "(-0)+1");
    // Re-parsing yields an equal value in context.
    assert_eq!(
        parse(&to_formula(&pow)).unwrap(),
        Expr::Binary(
            BinOp::Pow,
            Box::new(Expr::Unary(UnOp::Neg, num(2.0))),
            num(2.0)
        )
    );
}

#[test]
fn sheet_qualified_ref_error_literal_parses() {
    assert_eq!(parse("Sheet1!#REF!").unwrap(), Expr::Error(ExcelError::Ref));
    assert_eq!(
        parse("'2. Модель'!#REF!+1").unwrap(),
        Expr::Binary(BinOp::Add, Box::new(Expr::Error(ExcelError::Ref)), num(1.0))
    );
}

#[test]
fn three_d_reference_has_clear_error() {
    for f in [
        "Sheet1:Sheet3!A1",
        "SUM(Sheet1:Sheet3!A1:B2)",
        "'a b':'c d'!A1",
    ] {
        match parse(f) {
            Err(ParseError::Syntax { why, .. }) => {
                assert_eq!(why, "3D references are not supported", "{f}");
            }
            other => panic!("{f}: {:?}", other.map(|_| ())),
        }
    }
}
