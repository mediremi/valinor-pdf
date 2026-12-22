use super::*;

/// Table 39 /Order 3: the cubic passes through its samples, is the line
/// on linear samples, and between non-linear ones follows the slopes.
#[test]
fn test_cubic_between_samples() {
    assert_eq!(cubic_between(0.0, 64.0, 128.0, 255.0, 0.0), 64.0);
    assert_eq!(cubic_between(0.0, 64.0, 128.0, 255.0, 1.0), 128.0);
    assert!((cubic_between(0.0, 1.0, 2.0, 3.0, 0.25) - 1.25).abs() < 1e-12);
    // Midway: (-f0 + 9 f1 + 9 f2 - f3) / 16.
    let mid = cubic_between(0.0, 64.0, 128.0, 255.0, 0.5);
    assert!((mid - (9.0 * 64.0 + 9.0 * 128.0 - 255.0) / 16.0).abs() < 1e-9, "{mid}");
}

#[test]
fn domain_range_clamping() {
    let prog = b"{ 2.0 mul }";
    let result = evaluate_type4_clamped(prog, &[1.5], &[[0.0, 1.0]], &[[0.0, 1.0]]).unwrap();
    // Input 1.5 clamped to 1.0, * 2.0 = 2.0, clamped to 1.0
    assert_eq!(result, vec![1.0]);
}

// --- Regression tests for PLRM §8.2 corner cases ---

#[test]
fn program_is_send_sync() {
    // A compiled program is meant to live in a shared tint-transform
    // cache; verify it satisfies the marker bounds.
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Program>();
}

#[test]
fn program_compile_once_evaluate_many() {
    // Same compiled program, 1000 independent evaluations. Sanity-check
    // that there is no shared mutable state — outputs depend only on
    // inputs.
    let program = Program::compile(b"{ dup mul }").expect("compile");
    for i in 0..1000 {
        let x = (i as f64) * 0.001;
        let out = program.evaluate(&[x]).expect("eval");
        assert_eq!(out.len(), 1);
        // x*x within fp tolerance
        let want = x * x;
        assert!((out[0] - want).abs() < 1e-12, "i={i}: got {out:?}, want {want}");
    }
}

#[test]
fn program_evaluate_clamped_matches_wrapper() {
    // The wrapper should produce the same result as calling the typed
    // API directly.
    let program = Program::compile(b"{ 2.0 mul }").expect("compile");
    let direct = program
        .evaluate_clamped(&[1.5], &[[0.0, 1.0]], &[[0.0, 1.0]])
        .expect("direct");
    let via_fn = evaluate_type4_clamped(b"{ 2.0 mul }", &[1.5], &[[0.0, 1.0]], &[[0.0, 1.0]])
        .expect("via_fn");
    assert_eq!(direct, via_fn);
}
