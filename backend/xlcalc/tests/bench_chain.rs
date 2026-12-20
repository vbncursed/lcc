#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

use std::time::Instant;
use xlcalc::{ModelBuilder, Overrides, Value};

/// Micro-benchmark: `cargo test -p xlcalc --release --test bench_chain -- --ignored --nocapture`.
#[test]
#[ignore = "timing only"]
fn chain_of_30000_cells_timing() {
    let n = 30_000u32;
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("S");
    b.set_constant(s, 1, 1, Value::Number(1.0));
    for r in 2..=n {
        b.set_formula(s, 1, r, &format!("A{}*1.0001+B{}", r - 1, r), None)
            .unwrap();
        b.set_constant(s, 2, r, Value::Number(0.5));
    }
    let t = Instant::now();
    let m = b.build().unwrap();
    let built = t.elapsed();
    let t = Instant::now();
    let mut ev = m.evaluator(Overrides::new());
    let v = ev.value(s, 1, n);
    println!(
        "build {built:?}, eval of {n} chained cells {:?} -> {v:?}",
        t.elapsed()
    );
    assert!(matches!(v, Value::Number(_)));
}
