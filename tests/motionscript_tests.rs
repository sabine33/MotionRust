use std::path::Path;

use motionrust::lang::ir::ObjectKind;
use motionrust::lang::units::RgbaColor;
use motionrust::lang::{
    compile_project_str, migrate_yaml_text, CompileOptions, Severity, ValidationMode,
};

const HELLO_MOTION_V1: &str = r##"schema: motionrust/v1
project:
  name: Hello MotionRust
  settings:
    width: 1280
    height: 720
    fps: 30
    duration: 5s
    background: '#10151f'
compositions:
- id: intro
  name: Hello Motion
  duration: 5s
  background: '#10151f'
  objects:
  - id: blue-disc
    type: circle
    position:
    - 420
    - 240
    size:
    - 180
    - 180
    radius: 90
    style:
      fill: '#2d8cff'
    animations:
    - property: scale
      from: 0.1
      to: 1.0
      start: 0
      duration: 1.2
      easing: ease-out
    - property: x
      from: 120
      to: 420
      start: 0
      duration: 2.0
      easing: ease-in-out
  - id: accent-bar
    type: rectangle
    position:
    - 400
    - 490
    size:
    - 480
    - 12
    style:
      fill: '#f4b942'
    animations:
    - property: opacity
      from: 0
      to: 1
      start: 0.8
      duration: 0.8
      easing: ease-out
  - id: title
    type: text
    text: MOTIONRUST
    position:
    - 400
    - 390
    style:
      font: assets/DejaVuSans-Bold.ttf
      font_size: 72
      color: '#ffffff'
    animations:
    - property: y
      from: 470
      to: 390
      start: 0.4
      duration: 1.0
      easing: ease-out
"##;

const MOTIONSCRIPT_CORE_V2: &str = r##"schema: motionrust/v2
validation: strict
project:
  name: MotionScript Core Showcase
  version: 0.2.0
  description: Demonstrates all core MotionScript v2 language features
  author: MotionRust Team
  tags:
  - showcase
  - motionscript-v2
  metadata:
    aspect: '16:9'
  settings:
    width: 1920
    height: 1080
    fps: 60
    duration: 4s
    background: $canvas_bg
    color:
      color_space: srgb
      bit_depth: 8
      alpha_mode: straight
      palette:
        canvas_bg: '#0b1020'
        primary: '#38bdf8'
        accent: '#f59e0b'
        text_light: '#f8fafc'
    defaults:
      font: '@heading_font'
      font_size: 42
      color: $text_light
      opacity: 1.0
      anchor: top-left
      pivot: center
assets:
  heading_font:
    type: font
    src: assets/DejaVuSans-Bold.ttf
    preload: true
    metadata:
      family: DejaVu Sans
components:
  badge:
    name: Reusable Badge
    params:
      label:
        type: string
        required: true
      badge_color:
        default: $primary
    defaults:
      font_size: 28
    objects:
    - id: bg
      type: rect
      position:
      - 0px
      - 0px
      size:
      - 280px
      - 64px
      style:
        fill: '{{badge_color}}'
    - id: caption
      type: text
      text: '{{label}}'
      position:
      - 20px
      - 16px
      style:
        color: $text_light
default_composition: title-card
compositions:
- id: outro
  name: Outro Card
  duration: 120f
  background: rgba(11, 16, 32, 1.0)
  layers:
  - id: fg
    name: Foreground
    order: 1
    visible: true
    opacity: 90%
    objects:
    - id: outro-title
      type: text
      text: FIN
      position:
      - 50%
      - 45%
      anchor: center
      style:
        font_size: 96
        color: $accent
- id: title-card
  name: Title Card
  duration: 3500ms
  defaults:
    anchor: top-left
  layers:
  - id: overlay
    name: Overlay Badges
    order: 2
    visible: true
    opacity: 95%
    objects:
    - id: hero-badge
      type: instance
      component: badge
      position:
      - 120px
      - 120px
      props:
        label: MOTIONSCRIPT V2
        badge_color: $accent
  - id: stage
    name: Main Stage
    order: 1
    visible: true
    opacity: 1.0
    defaults:
      color: $text_light
    objects:
    - id: hero-group
      type: group
      position:
      - 10%
      - 25%
      size:
      - 0.8norm
      - 0.5norm
      scale: 1.0
      rotation: 0deg
      opacity: 0.9
      children:
      - id: panel
        type: rect
        position:
        - 0px
        - 0px
        size:
        - 100%
        - 100%
        style:
          fill: '#162038'
      - id: headline
        type: text
        text: MotionRust Engine
        position:
        - 48px
        - 64px
        style:
          font_size: 64
    - id: accent-dot
      type: circle
      parent: hero-group
      position:
      - 48px
      - 180px
      size:
      - 60px
      - 60px
      radius: 30px
      rotation: 0.25turn
      pivot:
      - 50%
      - 50%
      style:
        fill: $primary
"##;

#[test]
fn compiles_hello_motion_v1_with_auto_migration() {
    let out = compile_project_str(
        HELLO_MOTION_V1,
        Path::new("test/hello-motion.yaml"),
        Path::new("."),
        CompileOptions::default(),
    )
    .expect("io/yaml ok");
    assert!(
        !out.report.has_errors(),
        "unexpected errors: {}",
        out.report.format_all()
    );
    let proj = out.project.expect("compiled project");
    assert_eq!(proj.name, "Hello MotionRust");
    assert_eq!(proj.compositions.len(), 1);
    assert_eq!(proj.compositions[0].layers.len(), 1);
    assert_eq!(proj.compositions[0].layers[0].objects.len(), 3);
    assert!(out
        .report
        .diagnostics
        .iter()
        .any(|d| d.code == "I001" && d.severity == Severity::Info));
}

#[test]
fn compiles_motionscript_core_showcase_v2() {
    let out = compile_project_str(
        MOTIONSCRIPT_CORE_V2,
        Path::new("test/motionscript-core.yaml"),
        Path::new("."),
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("io/yaml ok");

    assert!(
        !out.report.has_errors(),
        "unexpected errors:\n{}",
        out.report.format_all()
    );
    let proj = out.project.expect("compiled project");
    assert_eq!(proj.name, "MotionScript Core Showcase");
    assert_eq!(proj.compositions.len(), 2);
    assert_eq!(proj.default_composition, "title-card");
    assert!(proj.assets.contains_key("heading_font"));

    let title_card = proj.composition(Some("title-card")).expect("title-card");
    assert!((title_card.duration_seconds - 3.5).abs() < 1e-6);
    assert_eq!(title_card.layers.len(), 2);
    // Ordered ascending: stage (order 1) before overlay (order 2)
    assert_eq!(title_card.layers[0].id, "stage");
    assert_eq!(title_card.layers[1].id, "overlay");

    // Check hierarchy & units on stage layer
    let stage = &title_card.layers[0];
    let hero_group = stage
        .objects
        .iter()
        .find(|o| o.id == "hero-group")
        .expect("hero-group");
    assert_eq!(hero_group.kind, ObjectKind::Group);
    assert!((hero_group.transform.position[0] - 192.0).abs() < 1e-3); // 10% of 1920
    assert!((hero_group.transform.position[1] - 270.0).abs() < 1e-3); // 25% of 1080
    assert!((hero_group.transform.size[0] - 1536.0).abs() < 1e-3); // 0.8norm of 1920

    let headline = stage
        .objects
        .iter()
        .find(|o| o.id == "headline")
        .expect("headline");
    assert_eq!(headline.parent_id.as_deref(), Some("hero-group"));
    // World position = hero-group (192, 270) + local (48, 64) = (240, 334)
    assert!((headline.transform.world_position[0] - 240.0).abs() < 1e-3);
    assert!((headline.transform.world_position[1] - 334.0).abs() < 1e-3);
    // Inherited opacity from hero-group (0.9)
    assert!((headline.transform.effective_opacity - 0.9).abs() < 1e-3);
    // Inherited font from project defaults
    assert!(headline.style.font_path.is_some());

    let dot = stage
        .objects
        .iter()
        .find(|o| o.id == "accent-dot")
        .expect("accent-dot");
    assert!((dot.transform.rotation_deg - 90.0).abs() < 1e-3); // 0.25turn
    assert_eq!(dot.style.fill, Some(RgbaColor::new(0x38, 0xbd, 0xf8, 255)));

    // Check component expansion on overlay layer
    let overlay = &title_card.layers[1];
    let badge_caption = overlay
        .objects
        .iter()
        .find(|o| o.id == "hero-badge::caption")
        .expect("expanded component child");
    assert_eq!(badge_caption.text.as_deref(), Some("MOTIONSCRIPT V2"));
    assert_eq!(badge_caption.style.font_size, Some(28.0)); // component defaults

    // Check inline composition with frame duration (120f at 60fps = 2.0s)
    let outro = proj.composition(Some("outro")).expect("outro");
    assert!((outro.duration_seconds - 2.0).abs() < 1e-6);
}

#[test]
fn migrates_v1_yaml_to_v2() {
    let v1_proj = "schema: motionrust/v1\nproject:\n  name: Test\n  settings:\n    width: 640\n    height: 360\n    fps: 30\n    duration: 2s\ncompositions: []\n";
    let (migrated, notes) = migrate_yaml_text(v1_proj).expect("migrate");
    assert!(migrated.contains("motionrust/v2"));
    assert!(!notes.is_empty());

    let v1_comp = "composition:\n  id: intro\nobjects:\n  - id: r1\n    type: rect\n";
    let (migrated_comp, _) = migrate_yaml_text(v1_comp).expect("migrate comp");
    assert!(migrated_comp.contains("layers:"));
    assert!(migrated_comp.contains("id: default"));
}

// --- Negative validation tests ---

fn compile_inline(yaml: &str, mode: ValidationMode) -> motionrust::lang::CompileOutput {
    compile_project_str(
        yaml,
        Path::new("test/video.yaml"),
        Path::new("."),
        CompileOptions {
            mode_override: Some(mode),
            ..Default::default()
        },
    )
    .expect("valid yaml syntax")
}

#[test]
fn rejects_unsupported_schema() {
    let yaml = r#"
schema: motionrust/v99
project:
  name: "Bad"
  settings:
    width: 100
    height: 100
    fps: 30
    duration: 1s
compositions: []
"#;
    let out = compile_inline(yaml, ValidationMode::Strict);
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E001"));
}

#[test]
fn rejects_invalid_dimensions_and_fps_and_empty_compositions() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Bad Settings"
  settings:
    width: 0
    height: 720
    fps: -5
    duration: 2s
compositions: []
"#;
    let out = compile_inline(yaml, ValidationMode::Permissive);
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E004"));
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E005"));
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E010"));
}

#[test]
fn rejects_duplicate_object_ids_and_parent_cycles() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Cycles"
  settings:
    width: 800
    height: 600
    fps: 30
    duration: 2s
compositions:
  - id: main
    layers:
      - id: base
        objects:
          - id: a
            type: group
            parent: b
          - id: b
            type: group
            parent: a
          - id: dup
            type: rect
          - id: dup
            type: circle
"#;
    let out = compile_inline(yaml, ValidationMode::Strict);
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E041"));
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E043"));
}

#[test]
fn rejects_unknown_parent_and_missing_component_and_missing_required_prop() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Refs"
  settings:
    width: 800
    height: 600
    fps: 30
    duration: 2s
components:
  card:
    params:
      title:
        type: string
        required: true
    objects:
      - id: label
        type: text
        text: "{{title}}"
compositions:
  - id: main
    layers:
      - id: base
        objects:
          - id: orphan
            type: rect
            parent: ghost
          - id: bad_inst
            type: instance
            component: nonexistent
          - id: incomplete_inst
            type: instance
            component: card
"#;
    let out = compile_inline(yaml, ValidationMode::Strict);
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E042"));
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E030"));
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E032"));
}

#[test]
fn detects_cyclic_component_instantiation() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "CompCycle"
  settings:
    width: 800
    height: 600
    fps: 30
    duration: 2s
components:
  comp_a:
    objects:
      - id: inner
        type: instance
        component: comp_b
  comp_b:
    objects:
      - id: inner
        type: instance
        component: comp_a
compositions:
  - id: main
    layers:
      - id: base
        objects:
          - id: root
            type: instance
            component: comp_a
"#;
    let out = compile_inline(yaml, ValidationMode::Strict);
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E031"));
}

#[test]
fn strict_vs_permissive_validation_modes() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Modes"
  settings:
    width: 800
    height: 600
    fps: 30
    duration: 2s
assets:
  missing_img:
    type: image
    src: "does/not/exist.png"
compositions:
  - id: main
    layers:
      - id: base
        objects:
          - id: mystery
            type: custom_widget
            opacity: 1.5
            unknown_prop: 42
"#;
    let strict_out = compile_inline(yaml, ValidationMode::Strict);
    assert!(strict_out.report.has_errors());
    assert!(strict_out.project.is_none());
    assert!(strict_out
        .report
        .diagnostics
        .iter()
        .any(|d| d.code == "E020"));
    assert!(strict_out
        .report
        .diagnostics
        .iter()
        .any(|d| d.code == "E050"));
    assert!(strict_out
        .report
        .diagnostics
        .iter()
        .any(|d| d.code == "E055"));
    assert!(strict_out
        .report
        .diagnostics
        .iter()
        .any(|d| d.code == "E002"));

    let perm_out = compile_inline(yaml, ValidationMode::Permissive);
    assert!(
        !perm_out.report.has_errors(),
        "permissive should downgrade non-fatal issues to warnings: {}",
        perm_out.report.format_all()
    );
    assert!(perm_out.report.warning_count() >= 4);
    assert!(perm_out.project.is_some());
}
