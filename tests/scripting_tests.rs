use motionrust::animation::{eval_expression_str, ExpressionContext};

fn eval(src: &str) -> f64 {
    eval_expression_str(src, &ExpressionContext::default()).unwrap()
}

#[test]
fn let_bindings_and_blocks() {
    assert!((eval("let a = 2; let b = a * 3; b + 1") - 7.0).abs() < 1e-9);
    assert!((eval("{ let x = 5; x * x }") - 25.0).abs() < 1e-9);
    // Block scoping: inner let must not leak and outer x stays intact.
    assert!((eval("let x = 2; { let x = 10; x } + x") - 12.0).abs() < 1e-9);
    // Plain expressions still work unchanged.
    assert!((eval("2 + 3 * 4") - 14.0).abs() < 1e-9);
}

#[test]
fn if_else_and_ternary() {
    assert_eq!(eval("if (3 > 2) 10 else 20"), 10.0);
    assert_eq!(eval("if 3 < 2 { 10 } else { 20 }"), 20.0);
    assert_eq!(eval("if (0) 1 else if (1) 2 else 3"), 2.0);
    assert_eq!(eval("if (0) 1"), 0.0);
    assert_eq!(eval("2 > 1 ? 5 : 9"), 5.0);
    assert_eq!(
        eval("let x = 4; if x >= 4 { let y = x * 2; y } else { 0 }"),
        8.0
    );
}

#[test]
fn user_functions_and_recursion() {
    assert!((eval("fn square(x) = x * x; square(7)") - 49.0).abs() < 1e-9);
    assert!((eval("fn add(a, b) = a + b; add(2, 3) * 2") - 10.0).abs() < 1e-9);
    assert!((eval("fn fact(n) = n <= 1 ? 1 : n * fact(n - 1); fact(6)") - 720.0).abs() < 1e-9);
    assert!(
        (eval("fn fib(n) = if n < 2 { n } else { fib(n - 1) + fib(n - 2) }; fib(10)") - 55.0).abs()
            < 1e-9
    );
    // Function bodies can be blocks with lets.
    assert!((eval("fn f(x) = { let y = x + 1; y * 2 }; f(4)") - 10.0).abs() < 1e-9);
    // Wrong arity is an error.
    let err = eval_expression_str("fn f(x) = x; f(1, 2)", &ExpressionContext::default());
    assert!(err.is_err());
}

#[test]
fn runaway_recursion_is_bounded() {
    let err = eval_expression_str(
        "fn loop(n) = loop(n + 1); loop(0)",
        &ExpressionContext::default(),
    );
    assert!(err.is_err());
    let msg = err.unwrap_err().to_string();
    assert!(
        msg.contains("recursion") || msg.contains("steps"),
        "got: {msg}"
    );
}

#[test]
fn deterministic_prng_and_noise() {
    let a = eval("hash(42)");
    let b = eval("hash(42)");
    assert_eq!(a, b);
    assert!((0.0..1.0).contains(&a));
    for i in 0..50 {
        let v = eval(&format!("hash({i})"));
        assert!((0.0..1.0).contains(&v), "hash({i}) out of range: {v}");
    }
    assert_eq!(eval("hash2(1.5, 2.5)"), eval("hash2(1.5, 2.5)"));
    assert_eq!(eval("rand(7)"), eval("hash(7)"));
    let n = eval("noise2(1.25, 3.5)");
    assert!((-1.0..=1.0).contains(&n));
    let f = eval("fbm(0.7, 4)");
    assert!((-1.0..=1.0).contains(&f));
    // Distinct inputs give distinct values (no constant stub).
    assert!(eval("hash(1)") != eval("hash(2)"));
}

#[test]
fn extended_math_builtins() {
    assert_eq!(eval("sign(-3)"), -1.0);
    assert_eq!(eval("sign(0)"), 0.0);
    assert!((eval("fract(2.75)") - 0.75).abs() < 1e-9);
    assert!((eval("trunc(-2.75)") + 2.0).abs() < 1e-9);
    assert!((eval("mod(-1, 4)") - 3.0).abs() < 1e-9);
    assert!((eval("wrap(9, 0, 4)") - 1.0).abs() < 1e-9);
    assert!((eval("pingpong(3, 2)") - 1.0).abs() < 1e-9);
    assert_eq!(eval("step(2, 1)"), 0.0);
    assert_eq!(eval("step(2, 3)"), 1.0);
    assert!((eval("remap(5, 0, 10, 0, 100)") - 50.0).abs() < 1e-9);
    assert!((eval("clamp01(1.7)") - 1.0).abs() < 1e-9);
    assert!((eval("hypot(3, 4)") - 5.0).abs() < 1e-9);
    assert!((eval("dist(0, 0, 3, 4)") - 5.0).abs() < 1e-9);
    assert!((eval("atan2(0, 1)") - 0.0).abs() < 1e-12);
    assert!((eval("log2(8)") - 3.0).abs() < 1e-9);
    assert!((eval("log10(1000)") - 3.0).abs() < 1e-9);
    assert!((eval("exp2(3)") - 8.0).abs() < 1e-9);
    assert!((eval("deg(pi)") - 180.0).abs() < 1e-9);
    assert!((eval("rad(180)") - std::f64::consts::PI).abs() < 1e-9);
    assert!((eval("min(4, 2, 9)") - 2.0).abs() < 1e-9);
    assert!((eval("max(4, 2, 9)") - 9.0).abs() < 1e-9);
    assert!((eval("ease_in(0.5)") - 0.125).abs() < 1e-9);
    assert!((eval("ease_out(0.5)") - 0.875).abs() < 1e-9);
    assert!((eval("ease_in_out(0.5)") - 0.5).abs() < 1e-9);
    // Scientific notation numbers.
    assert!((eval("1e-3 + 2.5E2") - 250.001).abs() < 1e-9);
}

#[test]
fn variables_from_context_are_visible_inside_functions() {
    let mut ctx = ExpressionContext::default();
    ctx.set("time", 0.5);
    ctx.set("budget", 100.0);
    let v = eval_expression_str(
        "fn scaled(x) = x * budget / 100; let base = 20; base + scaled(30) * sin(time)",
        &ctx,
    )
    .unwrap();
    let expected = 20.0 + 30.0 * 0.5_f64.sin();
    assert!((v - expected).abs() < 1e-9);
}
