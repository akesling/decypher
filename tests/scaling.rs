//! Parsing costs time linear in the depth of nested parentheses.
//!
//! Every `(` in expression position asks whether it opens a node pattern
//! (`(n)-[:R]->(m)`) or a grouped expression (`(1 + 2)`), which depends on
//! what follows the `)` that closes it. Finding that `)` by scanning for it
//! from every `(` costs time quadratic in the nesting depth.

use std::time::{Duration, Instant};

/// Parse `RETURN ((…(1)…)) AS n` with `depth` parentheses, `runs` times,
/// and return the fastest run (the least disturbed by anything else the
/// machine is doing).
fn fastest_parse(depth: usize, runs: usize) -> Duration {
    let query = format!("RETURN {}1{} AS n", "(".repeat(depth), ")".repeat(depth));
    (0..runs)
        .map(|_| {
            let started = Instant::now();
            decypher::parse(&query).expect("the query parses");
            started.elapsed()
        })
        .min()
        .expect("at least one run")
}

#[test]
fn nested_parentheses_parse_in_linear_time() {
    // The parser recurses once per level; give it the stack that takes.
    std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(|| {
            const SMALL: usize = 2_000;
            const FACTOR: usize = 8;
            // Warm up (allocator, page faults) before timing anything.
            fastest_parse(SMALL, 1);
            let small = fastest_parse(SMALL, 5);
            let large = fastest_parse(SMALL * FACTOR, 5);
            let ratio = large.as_secs_f64() / small.as_secs_f64().max(1e-9);
            // Linear: ~8x. Quadratic: ~64x. The bound sits three times
            // above linear and well below quadratic.
            assert!(
                ratio < (3 * FACTOR) as f64,
                "{FACTOR}x the depth took {ratio:.1}x the time \
                 ({small:?} at depth {SMALL}, {large:?} at depth {})",
                SMALL * FACTOR
            );
        })
        .expect("spawn")
        .join()
        .expect("parsing did not panic");
}
