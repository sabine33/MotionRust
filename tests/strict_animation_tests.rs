//! Animation mistakes must be reported instead of silently doing nothing.
use std::path::Path;

use motionrust::audit::lint_project;
use motionrust::lang::{compile_project_str, CompileOptions, CompileOutput, ValidationMode};

fn compile(animation: &str, mode: ValidationMode) -> CompileOutput {
    let source = format!(
        r##"
schema: motionrust/v1
project: {{name: t, settings: {{width: 640, height: 360, fps: 30, duration: 2s}}}}
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - {{id: d, type: circle, position: [10, 10], animations: [{animation}]}}
          - {{id: label, type: text, text: hi, position: [100, 100]}}
"##
    );
    let options = CompileOptions {
        mode_override: Some(mode),
        ..CompileOptions::default()
    };
    compile_project_str(&source, Path::new("t.yaml"), Path::new("."), options).expect("parse")
}

fn has(out: &CompileOutput, code: &str) -> bool {
    out.report.diagnostics.iter().any(|d| d.code == code)
}

#[test]
fn reports_silently_ignored_animation_mistakes() {
    for (animation, code) in [
        ("{property: x, to: 9, easing: elastic-out}", "E114"),
        (
            "{property: x, keyframes: [{time: 0, value: 1, easing: nope}]}",
            "E114",
        ),
        ("{property: blurr, to: 9}", "E115"),
        ("{preset: zoom-zap}", "E116"),
        ("{property: x, expression: 'sin(time) +'}", "E117"),
        ("{property: x, expression: 'sinn(time)'}", "E117"),
        ("{property: x, expression: 'tme * 2'}", "E117"),
    ] {
        for mode in [ValidationMode::Strict, ValidationMode::Permissive] {
            assert!(has(&compile(animation, mode), code), "{animation}");
        }
    }
}

#[test]
fn accepts_valid_animations() {
    for animation in [
        "{property: x, to: 9, easing: 'cubic-bezier(0.1, 0.2, 0.3, 1)'}",
        "{property: x, to: 9, easing: 'step(4, start)'}",
        "{property: custom.glow, to: 9}",
        "{preset: fade-in}",
        "{property: x, expression: 'value + audio.energy * sin(time)'}",
    ] {
        let out = compile(animation, ValidationMode::Strict);
        assert!(!out.report.has_errors(), "{animation}: {:?}", out.report);
    }
}

#[test]
fn lint_flags_text_without_font() {
    let out = compile("{preset: fade-in}", ValidationMode::Strict);
    let report = lint_project(&out.project.expect("project"), None, None);
    assert!(report.findings.iter().any(|f| f.code == "text_no_font"));
}

#[test]
fn expressions_allow_hash_comments() {
    let ctx = motionrust::animation::ExpressionContext::default();
    let value = motionrust::animation::eval_expression_str("# note\nlet a = 2; # two\na * 3", &ctx);
    assert!((value.expect("evaluates") - 6.0).abs() < 1e-9);
}
