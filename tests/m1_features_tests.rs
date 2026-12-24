use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use image::Rgba;
use motionrust::assets::AssetCache;
use motionrust::audit::lint_project;
use motionrust::blocks::BLOCKS;
use motionrust::lang::{compile_project_str, CompileOptions, CompiledProject, ValidationMode};
use motionrust::preview::{start_preview, PreviewOptions};
use motionrust::render::{apply_camera_view, render_composition_image};

fn compile(yaml: &str) -> CompiledProject {
    let out = compile_project_str(
        yaml,
        std::path::Path::new("test.yaml"),
        std::path::Path::new("."),
        CompileOptions::default(),
    )
    .expect("compile");
    assert!(
        !out.report.has_errors(),
        "diagnostics:\n{}",
        out.report.format_all()
    );
    out.project.expect("compiled project")
}

fn compile_with(yaml: &str, vars: &[(&str, &str)]) -> CompiledProject {
    let mut variables = BTreeMap::new();
    for (k, v) in vars {
        variables.insert(k.to_string(), v.to_string());
    }
    let out = compile_project_str(
        yaml,
        std::path::Path::new("test.yaml"),
        std::path::Path::new("."),
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            variables,
        },
    )
    .expect("compile");
    assert!(
        !out.report.has_errors(),
        "diagnostics:\n{}",
        out.report.format_all()
    );
    out.project.expect("compiled project")
}

#[test]
fn variables_substitute_into_text_colors_expressions_and_overrides() {
    let yaml = r##"
schema: motionrust/v1
variables:
  headline: "Hello Default"
  accent: "#38bdf8"
  budget: 25
project:
  name: "Vars"
  settings: {width: 320, height: 180, fps: 30, duration: 2s}
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: title
            type: text
            text: "${headline}"
            position: [10, 10]
            size: [300, 40]
            style: {font_size: 20, color: "${accent}"}
          - id: bar
            type: rect
            position: [10, 80]
            size: [100, 10]
            style: {fill: "${accent}"}
            animations:
              - property: scale.x
                start: 0s
                duration: 2s
                expression: "clamp(time, 0, 1) * ${budget} / 100"
"##;
    let p = compile(yaml);
    let comp = &p.compositions[0];
    let title = comp.layers[0]
        .objects
        .iter()
        .find(|o| o.id == "title")
        .unwrap();
    assert_eq!(title.text.as_deref(), Some("Hello Default"));
    assert_eq!(title.style.color.unwrap().r, 0x38);
    assert_eq!(
        p.variables.get("accent").map(String::as_str),
        Some("#38bdf8")
    );

    let p2 = compile_with(yaml, &[("headline", "Override!"), ("accent", "#f472b6")]);
    let comp2 = &p2.compositions[0];
    let title2 = comp2.layers[0]
        .objects
        .iter()
        .find(|o| o.id == "title")
        .unwrap();
    assert_eq!(title2.text.as_deref(), Some("Override!"));
    assert_eq!(title2.style.color.unwrap().r, 0xf4);
    assert_eq!(title2.style.color.unwrap().g, 0x72);
    assert_eq!(
        p2.variables.get("headline").map(String::as_str),
        Some("Override!")
    );
}

#[test]
fn unknown_variable_is_a_compile_error_e110() {
    let yaml = r##"
schema: motionrust/v1
project:
  name: "BadVar"
  settings: {width: 64, height: 64, fps: 30, duration: 1s}
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: t
            type: text
            text: "${missing}"
"##;
    let out = compile_project_str(
        yaml,
        std::path::Path::new("test.yaml"),
        std::path::Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E110"));
}

#[test]
fn escaped_and_list_form_variables() {
    let yaml = r##"
schema: motionrust/v1
variables:
  - {id: name, default: "Ada"}
  - {id: count, type: number, default: 3}
project:
  name: "Esc"
  settings: {width: 64, height: 64, fps: 30, duration: 1s}
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: t
            type: text
            text: "Hi ${name}, cost $${count} (${count})"
"##;
    let p = compile(yaml);
    let comp = &p.compositions[0];
    let t = &comp.layers[0].objects[0];
    assert_eq!(t.text.as_deref(), Some("Hi Ada, cost ${count} (3)"));
}

#[test]
fn camera_static_and_animated_transform() {
    let yaml = r##"
schema: motionrust/v1
project:
  name: "Cam"
  settings: {width: 200, height: 100, fps: 30, duration: 4s}
compositions:
  - id: main
    camera:
      zoom: 1.0
      target: [100, 50]
      animate:
        - {property: camera.zoom, from: 1.0, to: 2.0, start: 0s, duration: 2s, easing: linear}
        - {property: camera.position.x, from: 0, to: 40, start: 0s, duration: 2s, easing: linear}
        - {property: camera.rotation.z, from: 0, to: 10, start: 0s, duration: 2s, easing: linear}
    layers:
      - id: l
        objects:
          - id: bg
            type: rect
            position: [0, 0]
            size: [200, 100]
            style: {fill: "#101820"}
"##;
    let p = compile(yaml);
    let cam = p.compositions[0].camera.as_ref().expect("camera compiled");
    let s0 = cam.evaluate(0.0, 30.0);
    assert!((s0.zoom - 1.0).abs() < 1e-9);
    assert!((s0.position[0]).abs() < 1e-9);
    let s1 = cam.evaluate(1.0, 30.0);
    assert!((s1.zoom - 1.5).abs() < 1e-6);
    assert!((s1.position[0] - 20.0).abs() < 1e-6);
    assert!((s1.rotation_deg[2] - 5.0).abs() < 1e-6);
    let s2 = cam.evaluate(2.0, 30.0);
    assert!((s2.zoom - 2.0).abs() < 1e-6);
    // Identity camera at 0 vs no camera should render identically at t=0.
    let mut cache = AssetCache::new();
    let img = render_composition_image(&p.compositions[0], 0.0, &mut cache).unwrap();
    assert_eq!(img.dimensions(), (200, 100));
}

#[test]
fn camera_view_transform_pan_zoom_semantics() {
    // Left half red, right half blue: verify zoom/pan inverse mapping.
    let mut src = image::RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 255]));
    for y in 0..100 {
        for x in 0..100 {
            if x < 50 {
                src.put_pixel(x, y, Rgba([255, 0, 0, 255]));
            } else {
                src.put_pixel(x, y, Rgba([0, 0, 255, 255]));
            }
        }
    }
    let mut cam = motionrust::animation::CameraState {
        position: [0.0, 0.0, 0.0],
        target: [25.0, 50.0, 0.0],
        rotation_deg: [0.0, 0.0, 0.0],
        zoom: 2.0,
        fov_deg: 45.0,
    };
    let out = apply_camera_view(&src, &cam, Rgba([0, 0, 0, 255]));
    // screen 10 → world = 25 + (10-25)/2 = 17.5 (red)
    assert_eq!(out.get_pixel(10, 50).0, [255, 0, 0, 255]);
    // screen 90 → world = 25 + (90-25)/2 = 57.5 (blue)
    assert_eq!(out.get_pixel(90, 50).0, [0, 0, 255, 255]);
    // Pan camera right by 100px: world 0..100 shifts left 2x=200px → screen
    // samples no source pixels, so everything becomes fill.
    cam.position = [100.0, 0.0, 0.0];
    let out_pan = apply_camera_view(&src, &cam, Rgba([0, 255, 0, 255]));
    assert_eq!(out_pan.get_pixel(50, 50).0, [0, 255, 0, 255]);
    // Identity camera returns the exact source image.
    let identity = motionrust::animation::CameraState::default();
    let same = apply_camera_view(&src, &identity, Rgba([0, 0, 0, 255]));
    assert_eq!(same.get_pixel(10, 10).0, [255, 0, 0, 255]);
    assert_eq!(same.get_pixel(90, 10).0, [0, 0, 255, 255]);
}

#[test]
fn invalid_camera_zoom_is_diagnosed() {
    let yaml = r##"
schema: motionrust/v1
project:
  name: "BadCam"
  settings: {width: 64, height: 64, fps: 30, duration: 1s}
compositions:
  - id: main
    camera:
      zoom: 0
    layers:
      - id: l
        objects:
          - id: r
            type: rect
            size: [10, 10]
"##;
    let out = compile_project_str(
        yaml,
        std::path::Path::new("test.yaml"),
        std::path::Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E111"));
}

#[test]
fn lint_reports_static_scene_offscreen_and_missing_asset() {
    let yaml = r##"
schema: motionrust/v1
validation: permissive
project:
  name: "LintMe"
  settings: {width: 320, height: 180, fps: 30, duration: 4s, background: "#0b1020"}
assets:
  ghost:
    type: image
    src: "assets/does-not-exist.png"
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: off
            type: rect
            position: [2000, 2000]
            size: [40, 40]
            style: {fill: "#ffffff"}
          - id: mover
            type: rect
            position: [40, 40]
            size: [40, 40]
            style: {fill: "#38bdf8"}
            animations:
              - {property: x, from: 40, to: 120, start: 0s, duration: 1s}
"##;
    let p = compile(yaml);
    let report = lint_project(&p, None, None);
    let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
    assert!(codes.contains(&"missing_asset"), "codes: {codes:?}");
    assert!(codes.contains(&"object_offscreen"), "codes: {codes:?}");
    assert!(
        !codes.contains(&"sweep_static"),
        "animated scene flagged: {codes:?}"
    );
    assert!(report.has_errors());
}

#[test]
fn lint_flags_static_scene_and_low_contrast_text_only() {
    let yaml = r##"
schema: motionrust/v1
project:
  name: "StaticContrast"
  settings: {width: 320, height: 180, fps: 30, duration: 4s, background: "#000000"}
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: dim
            type: text
            text: "Hard to read"
            position: [40, 40]
            size: [240, 40]
            style: {font_size: 22, color: "#0a0a0a"}
"##;
    let p = compile(yaml);
    let report = lint_project(&p, None, None);
    let codes: Vec<&str> = report.findings.iter().map(|f| f.code.as_str()).collect();
    assert!(codes.contains(&"sweep_static"), "codes: {codes:?}");
    assert!(codes.contains(&"low_contrast"), "codes: {codes:?}");
}

#[test]
fn blocks_all_compile_and_one_renders() {
    let font = format!("{}/assets/DejaVuSans-Bold.ttf", env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("mr-blocks-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for block in BLOCKS {
        let block_path = dir.join(format!("{}.yaml", block.id));
        std::fs::write(&block_path, block.yaml).unwrap();
        let yaml = format!(
            r##"
schema: motionrust/v1
project:
  name: "Block {id}"
  settings:
    width: 400
    height: 300
    fps: 30
    duration: 2s
    background: "#0b1020"
    defaults:
      font: "@font"
assets:
  font:
    type: font
    src: "{font}"
includes:
  - path: "{id}.yaml"
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: inst
            type: instance
            component: {component}
            position: [80, 80]
"##,
            id = block.id,
            component = block.component,
            font = font
        );
        let out = compile_project_str(
            &yaml,
            &dir.join("video.yaml"),
            &dir,
            CompileOptions::default(),
        )
        .unwrap();
        assert!(
            !out.report.has_errors(),
            "block '{}' failed:\n{}",
            block.id,
            out.report.format_all()
        );
        assert!(out.project.is_some());
        // Render one quick check on a couple of representative blocks.
        if block.id == "cta-pill" || block.id == "progress-bar" {
            let project = out.project.unwrap();
            let mut cache = AssetCache::new();
            let img = render_composition_image(&project.compositions[0], 1.0, &mut cache).unwrap();
            let non_bg = img
                .pixels()
                .filter(|p| p.0[0] != 0x0b || p.0[1] != 0x10 || p.0[2] != 0x20)
                .count();
            assert!(
                non_bg > 200,
                "block {} rendered few pixels: {non_bg}",
                block.id
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn preview_server_serves_meta_html_and_frame() {
    let yaml = r##"
schema: motionrust/v1
project:
  name: "PreviewTest"
  settings: {width: 64, height: 48, fps: 10, duration: 1s, background: "#101820"}
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: r
            type: rect
            position: [8, 8]
            size: [32, 24]
            style: {fill: "#38bdf8"}
            animations:
              - {property: x, from: 8, to: 24, start: 0s, duration: 1s}
"##;
    let project = compile(yaml);
    let server = start_preview(
        project,
        PreviewOptions {
            composition: None,
            timeline: None,
            host: "127.0.0.1".to_string(),
            port: 0,
        },
    )
    .unwrap();
    let addr = server.addr;
    let get = |path: &str| -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).unwrap();
        let split = buf
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("http headers");
        let head = String::from_utf8_lossy(&buf[..split]).to_string();
        (head, buf[split + 4..].to_vec())
    };
    let (head, body) = get("/meta");
    assert!(head.contains("200 OK"), "meta head: {head}");
    let meta: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(meta["width"], 64);
    assert_eq!(meta["height"], 48);
    assert_eq!(meta["compositions"][0]["id"], "main");

    let (head, body) = get("/");
    assert!(head.contains("text/html"), "index head: {head}");
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("MotionRust Preview"));

    let (head, body) = get("/frame?t=0.5");
    assert!(head.contains("200 OK"), "frame head: {head}");
    assert!(head.contains("image/jpeg"));
    assert!(body.len() > 100);
    assert_eq!(&body[..2], &[0xFF, 0xD8], "expected JPEG magic");

    let (head, body) = get("/frame?t=0.5&format=png");
    assert!(head.contains("image/png"));
    assert_eq!(&body[..4], &[0x89, b'P', b'N', b'G']);

    let (head, _) = get("/nope");
    assert!(head.contains("404"));

    drop(server);
}
