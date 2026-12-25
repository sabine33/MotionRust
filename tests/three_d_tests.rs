//! Phase 1 native 3D tests: schema/compiler validation for `mesh`, `light`
//! and the perspective camera, plus deterministic rendering and z-buffer
//! occlusion checks.

use std::path::Path;

use motionrust::assets::AssetCache;
use motionrust::lang::{compile_project_str, CompileOptions, CompileOutput, ValidationMode};

fn compile(yaml: &str) -> CompileOutput {
    compile_project_str(
        yaml,
        Path::new("three-d-test.yaml"),
        Path::new(env!("CARGO_MANIFEST_DIR")),
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("yaml parses")
}

fn base_project(objects: &str, camera: &str) -> String {
    format!(
        r##"
schema: motionrust/v1
validation: strict
project:
  name: "3D Test"
  settings:
    width: 320
    height: 180
    fps: 30
    duration: 1s
    background: "#000000"
compositions:
  - id: main
    duration: 1s
    camera:
{camera}
    layers:
      - id: scene
        objects:
{objects}
"##
    )
}

const DEFAULT_CAMERA: &str = r##"      projection: perspective
      fov: 45
      position: [0, 0, 100]
      target: [0, 0, 0]
      sky: none
      ssaa: 1"##;

#[test]
fn strict_schema_accepts_mesh_light_and_3d_camera() {
    let yaml = base_project(
        r##"          - id: key
            type: light
            position: [0, 40, 80]
            light:
              kind: point
              color: "#ffffff"
              intensity: 2.0
          - id: orb
            type: mesh
            position: [0, 0, 0]
            rotation: [10, 20, 30]
            mesh:
              primitive: sphere
              radius: 18
              segments: 24
              rings: 12
              material:
                pattern: earth
                color: "#0a2f6e"
                color2: "#2f7a3e"
                roughness: 0.5
                specular: 0.4
                atmosphere: "#57a8ff"
                atmosphere_strength: 0.8
                seed: 3
          - id: probe
            type: mesh
            mesh:
              vertices:
                - [0, 10, 0]
                - [-10, -10, 0]
                - [10, -10, 0]
              faces:
                - [0, 1, 2]
              material:
                color: "#ff8800"
"##,
        DEFAULT_CAMERA,
    );
    let out = compile(&yaml);
    assert!(
        !out.report.has_errors(),
        "unexpected errors:\n{}",
        out.report.format_all()
    );
    let project = out.project.expect("compiled project");
    let comp = project.composition(Some("main")).unwrap();
    let cam = comp.camera.as_ref().expect("camera");
    assert!(cam.is_perspective());
    assert!((cam.settings3d.near - 1.0).abs() < 1e-6);
    let objects = &comp.layers[0].objects;
    let orb = objects.iter().find(|o| o.id == "orb").unwrap();
    let mesh = orb.mesh.as_ref().expect("compiled mesh");
    assert!(mesh.vertex_count() > 100);
    assert!(mesh.triangle_count() > 100);
    assert_eq!(mesh.material.atmosphere_strength, 0.8);
    let probe = objects.iter().find(|o| o.id == "probe").unwrap();
    assert_eq!(probe.mesh.as_ref().unwrap().triangle_count(), 1);
    let key = objects.iter().find(|o| o.id == "key").unwrap();
    assert!(key.light.is_some());
    assert!((orb.transform.rotation_xyz_deg[1] - 20.0).abs() < 1e-3);
    assert!((orb.transform.position_z).abs() < 1e-3);
}

#[test]
fn renders_mesh_deterministically_and_ignores_sky_without_meshes() {
    let yaml = base_project(
        r##"          - id: key
            type: light
            position: [0, 30, 100]
            light:
              kind: point
              intensity: 2.0
              color: "#ffffff"
          - id: orb
            type: mesh
            mesh:
              primitive: sphere
              radius: 22
              segments: 24
              rings: 12
              material:
                pattern: noise
                color: "#ff9a3c"
                color2: "#2a4c9c"
                scale: 2.0
                seed: 5
"##,
        DEFAULT_CAMERA,
    );
    let out = compile(&yaml);
    assert!(!out.report.has_errors(), "{}", out.report.format_all());
    let project = out.project.unwrap();
    let comp = project.composition(Some("main")).unwrap();
    let mut cache = AssetCache::new();
    let img1 = motionrust::render::render_composition_image(comp, 0.25, &mut cache).unwrap();
    let img2 = motionrust::render::render_composition_image(comp, 0.25, &mut cache).unwrap();
    assert_eq!(
        img1.as_raw(),
        img2.as_raw(),
        "3D frames must be deterministic"
    );
    // The lit sphere covers the centre; the corners stay black.
    let center = img1.get_pixel(160, 90);
    assert!(
        center[0] as u32 + center[1] as u32 + center[2] as u32 > 40,
        "expected lit pixels at centre, got {:?}",
        center
    );
    let corner = img1.get_pixel(2, 2);
    assert_eq!(corner.0, [0, 0, 0, 255]);
}

#[test]
fn depth_buffer_keeps_near_mesh_in_front() {
    let yaml = base_project(
        r##"          - id: ambient
            type: light
            light: {kind: ambient, color: "#ffffff", intensity: 0.1}
          - id: near_red
            type: mesh
            position: [0, 0, 20]
            mesh:
              primitive: sphere
              radius: 12
              segments: 24
              rings: 12
              material:
                pattern: solid
                color: "#ff0000"
                emissive: "#ff0000"
                emissive_strength: 1.4
          - id: far_green
            type: mesh
            position: [0, 0, -20]
            mesh:
              primitive: sphere
              radius: 12
              segments: 24
              rings: 12
              material:
                pattern: solid
                color: "#00ff00"
                emissive: "#00ff00"
                emissive_strength: 1.4
"##,
        DEFAULT_CAMERA,
    );
    let out = compile(&yaml);
    assert!(!out.report.has_errors(), "{}", out.report.format_all());
    let project = out.project.unwrap();
    let comp = project.composition(Some("main")).unwrap();
    let mut cache = AssetCache::new();
    let img = motionrust::render::render_composition_image(comp, 0.0, &mut cache).unwrap();
    let mut red = 0usize;
    let mut green = 0usize;
    for px in img.pixels() {
        if px[0] > 60 && px[0] > px[1] + 30 {
            red += 1;
        }
        if px[1] > 60 && px[1] > px[0] + 30 {
            green += 1;
        }
    }
    assert!(red > 200, "near red sphere should be visible, red={red}");
    assert_eq!(green, 0, "far green sphere must be hidden by the z-buffer");
}

#[test]
fn invalid_mesh_and_camera_values_are_reported_in_strict_mode() {
    let bad_mesh = base_project(
        r##"          - id: bad
            type: mesh
            mesh:
              primitive: teapot
              material:
                pattern: solid
                bogus_field: 1
"##,
        DEFAULT_CAMERA,
    );
    let out = compile(&bad_mesh);
    let text = out.report.format_all();
    assert!(out.report.has_errors(), "expected strict errors");
    assert!(text.contains("E113"), "expected mesh error E113:\n{text}");
    assert!(
        text.contains("E002"),
        "expected unknown-field error E002:\n{text}"
    );

    let bad_camera = base_project(
        r##"          - id: orb
            type: mesh
            mesh: {primitive: sphere, radius: 10, segments: 12, rings: 6}
"##,
        r##"      projection: fish-eye
      fov: 500
      position: [0, 0, 100]"##,
    );
    let out = compile(&bad_camera);
    let text = out.report.format_all();
    assert!(out.report.has_errors());
    assert!(text.contains("E112"), "expected camera error E112:\n{text}");
}
