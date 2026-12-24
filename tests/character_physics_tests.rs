use motionrust::assets::AssetCache;
use motionrust::lang::{compile_project_str, CompileOptions};
use motionrust::render::render_composition_image;
use std::path::Path;

const PROJECT: &str = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Rig Physics Integration"
  settings:
    width: 160
    height: 100
    fps: 30
    duration: 1s
    background: "#10151f"
default_composition: main
compositions:
  - id: main
    layers: []
characters:
  rigs:
    - id: test_rig
      bones:
        - { id: root, length: 12, position: { x: 0, y: 0 } }
        - { id: arm, parent: root, length: 8, position: { x: 4, y: 0 } }
      clips:
        - id: idle
          duration: 1
          tracks:
            - bone: arm
              keyframes:
                - { time: 0, rotation: 0 }
                - { time: 1, rotation: 90 }
      states:
        - id: idle
          clip: idle
      meshes:
        - id: body
          color: [230, 190, 140, 255]
          vertices:
            - { position: { x: 0, y: 0 }, weights: [{ bone: root, weight: 1 }] }
            - { position: { x: 20, y: 0 }, weights: [{ bone: root, weight: 1 }] }
            - { position: { x: 20, y: 20 }, weights: [{ bone: root, weight: 1 }] }
            - { position: { x: 0, y: 20 }, weights: [{ bone: root, weight: 1 }] }
          triangles: [[0, 1, 2], [0, 2, 3]]
      expressions:
        happy: { mouth_open: 0.5 }
  characters:
    - id: hero
      rig: test_rig
      position: { x: 40, y: 40 }
      state: idle
      expression: happy
physics:
  fixed_dt: 0.016666667
  substeps: 1
  gravity: { x: 0, y: 10 }
  bodies:
    - id: floor
      body_type: fixed
      shape: { box: { half_width: 80, half_height: 3 } }
      position: { x: 80, y: 95 }
    - id: ball
      body_type: dynamic
      shape: { circle: { radius: 5 } }
      position: { x: 20, y: 20 }
      mass: 1
      restitution: 0.5
"##;

fn compile() -> motionrust::lang::CompiledProject {
    let out = compile_project_str(
        PROJECT,
        Path::new("test.yaml"),
        Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(!out.report.has_errors(), "{:?}", out.report);
    out.project.unwrap()
}

#[test]
fn yaml_compiles_character_rig_and_physics_scene() {
    let project = compile();
    let comp = project.composition(None).unwrap();
    assert_eq!(comp.characters.rigs.len(), 1);
    assert_eq!(comp.characters.characters.len(), 1);
    assert_eq!(comp.physics.bodies.len(), 2);
}

#[test]
fn character_and_physics_are_rendered_into_composition_frame() {
    let project = compile();
    let comp = project.composition(None).unwrap();
    let mut cache = AssetCache::new();
    let image = render_composition_image(comp, 0.5, &mut cache).unwrap();
    assert_eq!(image.dimensions(), (160, 100));
    assert!(image.pixels().any(|p| p[0] > 80 || p[1] > 80 || p[2] > 80));
}

#[test]
fn invalid_character_hierarchy_is_rejected_during_compile() {
    let bad = PROJECT.replace("parent: root", "parent: missing");
    let out = compile_project_str(
        &bad,
        Path::new("bad.yaml"),
        Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E071"));
}

#[test]
#[allow(clippy::no_effect_replace)]
fn invalid_physics_reference_is_rejected_during_compile() {
    let bad = PROJECT
        .replace("id: ball", "id: ball")
        .replace("half_width: 80", "half_width: 80");
    let bad = bad
        .replace("id: floor", "id: floor")
        .replace("id: ball", "id: ball");
    let bad = bad.replace(
        "bodies:\n    - id: floor",
        "joints:\n    - { a: floor, b: missing, kind: revolute }\n  bodies:\n    - id: floor",
    );
    let out = compile_project_str(
        &bad,
        Path::new("bad-physics.yaml"),
        Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E072"));
}
