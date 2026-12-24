//! Regression tests for the "full-fledged 2D animation" capabilities:
//! animated parent/child hierarchy, per-object effect stacks, animated SVG
//! path morphing, textured/deformable skinned meshes, and automatic lip-sync.
//!
//! These cover the features that make realistic speaking-head characters
//! possible, and each one failed (or was unimplemented) before.

use std::path::Path;

use image::{imageops, Rgba, RgbaImage};

use motionrust::assets::AssetCache;
use motionrust::lang::{compile_project_str, CompileOptions};
use motionrust::render::render_composition_image;

fn compile(src: &str) -> motionrust::lang::CompiledProject {
    let out = compile_project_str(
        src,
        Path::new("test.yaml"),
        Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(!out.report.has_errors(), "compile errors: {:?}", out.report);
    out.project.unwrap()
}

fn render(src: &str, time: f64) -> RgbaImage {
    let project = compile(src);
    let comp = project.composition(None).unwrap();
    let mut cache = AssetCache::new();
    render_composition_image(comp, time, &mut cache).unwrap()
}

/// Centroid of the pixels that differ from the background.
fn ink_centroid(image: &RgbaImage, bg: [u8; 3]) -> Option<(f64, f64)> {
    let mut sum = (0.0f64, 0.0f64);
    let mut count = 0.0f64;
    for (x, y, p) in image.enumerate_pixels() {
        let diff = (p.0[0] as i32 - bg[0] as i32).abs()
            + (p.0[1] as i32 - bg[1] as i32).abs()
            + (p.0[2] as i32 - bg[2] as i32).abs();
        if diff > 30 {
            sum.0 += x as f64;
            sum.1 += y as f64;
            count += 1.0;
        }
    }
    if count == 0.0 {
        None
    } else {
        Some((sum.0 / count, sum.1 / count))
    }
}

const GROUP_SCENE: &str = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Group"
  settings: { width: 300, height: 300, fps: 30, duration: 2s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: head
            type: group
            position: [50, 150]
            animations:
              - property: position.x
                from: 50
                to: 250
                start: 0s
                duration: 2s
                easing: linear
          - id: child
            type: circle
            parent: head
            anchor: center
            position: [0, 0]
            size: [40, 40]
            style: { fill: "#ff5500" }
"##;

#[test]
fn animating_a_parent_moves_its_children() {
    // Before this worked, the circle stayed at its compiled position because
    // the child transform was never updated by the parent's animation.
    let at_start = ink_centroid(&render(GROUP_SCENE, 0.0), [0, 0, 0]).unwrap();
    let mid = ink_centroid(&render(GROUP_SCENE, 1.0), [0, 0, 0]).unwrap();
    let end = ink_centroid(&render(GROUP_SCENE, 2.0), [0, 0, 0]).unwrap();
    assert!((at_start.0 - 50.0).abs() < 3.0, "start x {at_start:?}");
    assert!((mid.0 - 150.0).abs() < 3.0, "mid x {mid:?}");
    assert!((end.0 - 250.0).abs() < 3.0, "end x {end:?}");
}

#[test]
fn parent_rotation_rotates_children_around_it() {
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Rot"
  settings: { width: 300, height: 300, fps: 30, duration: 2s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: pivot
            type: group
            position: [150, 150]
            animations:
              - property: rotation
                from: 0
                to: 180
                start: 0s
                duration: 2s
                easing: linear
          - id: arm
            type: rect
            parent: pivot
            anchor: center
            position: [60, 0]
            size: [40, 10]
            style: { fill: "#33dd88" }
"##;
    let start = ink_centroid(&render(src, 0.0), [0, 0, 0]).unwrap();
    let end = ink_centroid(&render(src, 2.0), [0, 0, 0]).unwrap();
    // At t=0 the arm is to the right of the pivot; at 180deg it is to the left.
    assert!(
        start.0 > 180.0,
        "arm should start right of pivot, got {start:?}"
    );
    assert!(end.0 < 120.0, "arm should end left of pivot, got {end:?}");
}

#[test]
fn per_object_effects_change_only_that_object() {
    // A drop shadow must add pixels outside the shape without touching a
    // separate object elsewhere on the canvas.
    let base = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Fx"
  settings: { width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: box
            type: rect
            position: [40, 40]
            size: [60, 60]
            EFX_STYLE
          - id: far
            type: rect
            position: [150, 150]
            size: [20, 20]
            style: { fill: "#204060" }
"##;
    let plain = render(
        &base.replace("EFX_STYLE", r###"style: { fill: "#ffffff" }"###),
        0.0,
    );
    let shadowed = render(
        &base.replace(
            "EFX_STYLE",
            r###"style: { fill: "#ffffff" }
            effects:
              - type: drop_shadow
                dx: 12
                dy: 12
                blur: 6
                color: [255, 0, 0, 255]
                opacity: 1.0"###,
        ),
        0.0,
    );

    // The far object must be pixel-identical in both renders.
    for (x, y) in [(155u32, 155u32), (160, 160), (150, 150)] {
        assert_eq!(
            plain.get_pixel(x, y).0,
            shadowed.get_pixel(x, y).0,
            "unrelated object changed at ({x},{y})"
        );
    }
    // The shadow should introduce red pixels right/below the box.
    let red = shadowed
        .pixels()
        .filter(|p| p.0[0] > 60 && p.0[1] < 60 && p.0[2] < 60)
        .count();
    assert!(red > 50, "expected shadow pixels, found {red}");
    let plain_red = plain
        .pixels()
        .filter(|p| p.0[0] > 60 && p.0[1] < 60 && p.0[2] < 60)
        .count();
    assert_eq!(plain_red, 0, "no red without the shadow effect");
}

#[test]
fn animated_svg_path_morphs_between_keyframes() {
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Morph"
  settings: { width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: mouth
            type: path
            position: [0, 0]
            size: [200, 200]
            path: "M 50 100 C 70 95, 130 95, 150 100 C 130 105, 70 105, 50 100 Z"
            style: { fill: "#ff0000" }
            animations:
              - property: path
                start: 0s
                duration: 1s
                keyframes:
                  - time: 0s
                    value: "M 50 100 C 70 95, 130 95, 150 100 C 130 105, 70 105, 50 100 Z"
                  - time: 1s
                    value: "M 50 100 C 70 60, 130 60, 150 100 C 130 140, 70 140, 50 100 Z"
"##;
    let red_height = |image: &RgbaImage| -> u32 {
        let mut min_y = u32::MAX;
        let mut max_y = 0;
        for (_, y, p) in image.enumerate_pixels() {
            if p.0[0] > 150 && p.0[1] < 80 && p.0[2] < 80 {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
        if min_y == u32::MAX {
            0
        } else {
            max_y - min_y
        }
    };
    let at_start = red_height(&render(src, 0.0));
    let at_end = red_height(&render(src, 1.0));
    assert!(
        at_end > at_start + 10,
        "morph should open the shape: {at_start} -> {at_end}"
    );
}

#[test]
fn textured_skinned_mesh_renders_art_not_wireframe() {
    // Build a small texture, write it next to a project, and confirm the rig
    // draws filled textured triangles (dense coverage) rather than lines.
    let dir = std::env::temp_dir().join(format!("mr-mesh-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let tex_path = dir.join("skin.png");
    let mut tex = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
    for y in 0..64 {
        for x in 0..64 {
            tex.put_pixel(x, y, Rgba([220, 170, 140, 255]));
        }
    }
    tex.save(&tex_path).unwrap();

    let src = format!(
        r##"
schema: motionrust/v2
validation: strict
project:
  name: "Mesh"
  settings: {{ width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }}
default_composition: main
compositions:
  - id: main
    layers: []
characters:
  rigs:
    - id: r
      bones:
        - {{ id: root, length: 0, position: {{ x: 0, y: 0 }} }}
      meshes:
        - id: face
          texture: "{tex}"
          vertices:
            - {{ position: {{ x: 40, y: 40 }}, weights: [{{ bone: root, weight: 1 }}], uv: [0, 0] }}
            - {{ position: {{ x: 160, y: 40 }}, weights: [{{ bone: root, weight: 1 }}], uv: [64, 0] }}
            - {{ position: {{ x: 160, y: 160 }}, weights: [{{ bone: root, weight: 1 }}], uv: [64, 64] }}
            - {{ position: {{ x: 40, y: 160 }}, weights: [{{ bone: root, weight: 1 }}], uv: [0, 64] }}
          triangles: [[0, 1, 2], [0, 2, 3]]
  characters:
    - id: hero
      rig: r
      position: {{ x: 0, y: 0 }}
"##,
        tex = tex_path.display()
    );
    let image = render(&src, 0.0);
    let skin = image
        .pixels()
        .filter(|p| p.0[0] > 170 && p.0[1] > 120 && p.0[2] > 90)
        .count();
    // A wireframe would cover a tiny fraction of the 120x120 quad (~14400 px).
    assert!(
        skin > 10_000,
        "mesh should be filled with texture, got {skin} skin pixels"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn expression_deformation_moves_mesh_vertices() {
    // A mesh with a `mouth_open` deform must actually move when the channel
    // is set, which is what lets lip-sync drive geometry.
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Deform"
  settings: { width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers: []
characters:
  rigs:
    - id: r
      bones:
        - { id: root, length: 0, position: { x: 0, y: 0 } }
      meshes:
        - id: face
          color: [255, 255, 255, 255]
          vertices:
            - { position: { x: 40, y: 40 }, weights: [{ bone: root, weight: 1 }] }
            - { position: { x: 160, y: 40 }, weights: [{ bone: root, weight: 1 }] }
            - { position: { x: 160, y: 100 }, weights: [{ bone: root, weight: 1 }] }
          triangles: [[0, 1, 2]]
          deform:
            - channel: mouth_open
              offsets:
                - [2, 0, 60]
      expressions:
        open: { mouth_open: 1.0 }
  characters:
    - id: hero
      rig: r
      position: { x: 0, y: 0 }
      expression: open
"##;
    let image = render(src, 0.0);
    let white = image
        .pixels()
        .filter(|p| p.0[0] > 200 && p.0[1] > 200 && p.0[2] > 200)
        .count();
    // Undeformed triangle is 60x60/2 = 1800 px. Deforming one vertex downward
    // grows it; anything clearly larger proves the channel was applied.
    assert!(
        white > 2000,
        "expression deform should enlarge the mesh, got {white} px"
    );
}

#[test]
fn lipsync_channels_track_audio_energy() {
    use motionrust::lipsync::derive_track;
    let sr = 24_000u32;
    // Half a second of silence, then half a second of loud tone.
    let mut pcm = vec![0.0f32; sr as usize / 2];
    for i in 0..(sr as usize / 2) {
        let t = i as f64 / sr as f64;
        pcm.push(((t * 220.0 * std::f64::consts::TAU).sin() * 0.8) as f32);
    }
    let track = derive_track(&pcm, sr, 30.0, 1.0);
    let quiet = track.sample(0.1).unwrap();
    let loud = track.sample(0.85).unwrap();
    assert!(
        quiet.mouth_open < 0.1,
        "silence should rest the mouth, got {}",
        quiet.mouth_open
    );
    assert!(
        loud.mouth_open > quiet.mouth_open + 0.2,
        "speech should open the mouth more than silence ({} vs {})",
        loud.mouth_open,
        quiet.mouth_open
    );
    assert!(loud.energy > quiet.energy, "energy should follow amplitude");
}

#[test]
fn anchored_and_unanchored_objects_place_predictably() {
    // Regression test for the classic authoring trap: with the default
    // top-left anchor, `position` is the box's corner; with `anchor: center`
    // it is the centre. Both must land where documented.
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Anchor"
  settings: { width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: corner
            type: rect
            position: [20, 20]
            size: [40, 40]
            style: { fill: "#00ff00" }
          - id: centred
            type: rect
            anchor: center
            position: [140, 140]
            size: [40, 40]
            style: { fill: "#0000ff" }
"##;
    let image = render(src, 0.0);
    // Green square occupies x,y in 20..60; its centre is (40,40).
    let green = ink_centroid(
        &RgbaImage::from_fn(200, 200, |x, y| {
            if x < 100 {
                *image.get_pixel(x, y)
            } else {
                Rgba([0, 0, 0, 255])
            }
        }),
        [0, 0, 0],
    )
    .unwrap();
    assert!(
        (green.0 - 40.0).abs() < 2.0 && (green.1 - 40.0).abs() < 2.0,
        "top-left anchored rect centre should be (40,40), got {green:?}"
    );
    let blue = ink_centroid(
        &RgbaImage::from_fn(200, 200, |x, y| {
            if x >= 100 {
                *image.get_pixel(x, y)
            } else {
                Rgba([0, 0, 0, 255])
            }
        }),
        [0, 0, 0],
    )
    .unwrap();
    assert!(
        (blue.0 - 140.0).abs() < 2.0 && (blue.1 - 140.0).abs() < 2.0,
        "centre anchored rect centre should be (140,140), got {blue:?}"
    );
}

/// Keep the imageops import meaningful for future additions.
#[allow(dead_code)]
fn _resize_roundtrip(img: &RgbaImage) -> RgbaImage {
    imageops::resize(img, 10, 10, imageops::FilterType::Nearest)
}

#[test]
fn audio_react_exposes_channels_to_expressions() {
    use motionrust::animation::{eval_expression_str, AudioChannels, ExpressionContext};
    let mut ctx = ExpressionContext::default();
    ctx.set("time", 1.0);
    ctx.merge_audio_channels(&AudioChannels {
        energy: 0.8,
        mouth_open: 0.6,
        mouth_wide: 0.2,
        mouth_round: 0.1,
    });
    // Expressions can read the channels both namespaced and bare.
    let a = eval_expression_str("audio.energy * 10", &ctx).unwrap();
    assert!(
        (a - 8.0).abs() < 1e-4,
        "audio.energy should be 0.8, got {a}"
    );
    let b = eval_expression_str("mouth_open * 100", &ctx).unwrap();
    assert!((b - 60.0).abs() < 1e-4, "mouth_open should be 0.6, got {b}");
    // And combine with ordinary variables.
    let c = eval_expression_str("time + audio.mouth_wide", &ctx).unwrap();
    assert!((c - 1.2).abs() < 1e-4, "combined expression, got {c}");
}

#[test]
fn audio_react_block_validates_and_reports_missing_file() {
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "A"
  settings: { width: 64, height: 64, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    audio_react:
      src: "nope-does-not-exist.wav"
    layers: []
"##;
    let out = compile_project_str(
        src,
        Path::new("test.yaml"),
        Path::new("."),
        CompileOptions::default(),
    )
    .unwrap();
    assert!(
        out.report.has_errors(),
        "a missing audio_react source must be a compile error"
    );
}

#[test]
fn rim_light_brightens_toward_the_light_and_fades_away() {
    // A -35deg light comes from the upper right, so the top-right rim must be
    // brighter than the lower-left rim.
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Rim"
  settings: { width: 300, height: 300, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: head
            type: ellipse
            anchor: center
            position: [150, 150]
            size: [180, 200]
            effects:
              - type: rim_light
                angle_degrees: -35
                width: 14
                color: [255, 255, 255, 255]
                intensity: 1.0
            style: { fill: "#404040" }
"##;
    let image = render(src, 0.0);
    let lum = |x: u32, y: u32| -> u32 {
        let p = image.get_pixel(x, y).0;
        p[0] as u32 + p[1] as u32 + p[2] as u32
    };
    // Scan outward along two opposing diagonals and take the brightest sample
    // inside the silhouette: the lit side must beat the shadowed side.
    let rim_along = |dx: f64, dy: f64| -> u32 {
        let mut best = 0;
        for r in 60..130 {
            let x = 150.0 + dx * r as f64;
            let y = 150.0 + dy * r as f64;
            if x < 0.0 || y < 0.0 || x >= 300.0 || y >= 300.0 {
                continue;
            }
            best = best.max(lum(x as u32, y as u32));
        }
        best
    };
    // Light at -35deg => direction (cos,sin) = (0.82, -0.57): up and to the right.
    let lit = rim_along(0.82, -0.57);
    let shadowed = rim_along(-0.82, 0.57);
    assert!(
        lit > shadowed + 60,
        "rim should favour the lit side: lit {lit} vs shadowed {shadowed}"
    );
}

#[test]
fn directional_fade_darkens_the_far_end() {
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Fade"
  settings: { width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: panel
            type: rect
            position: [40, 40]
            size: [120, 120]
            effects:
              - type: directional_fade
                angle_degrees: 90
                span: 0.6
                color: [0, 0, 0, 255]
            style: { fill: "#ffffff" }
"##;
    let image = render(src, 0.0);
    let lum = |x: u32, y: u32| image.get_pixel(x, y).0[0] as u32;
    let top = lum(100, 45);
    let bottom = lum(100, 155);
    assert!(
        top > bottom + 60,
        "fade should darken the bottom: top {top} vs bottom {bottom}"
    );
}

#[test]
fn all_fourteen_blend_modes_compile_and_differ() {
    let make = |mode: &str| {
        format!(
            r##"
schema: motionrust/v2
validation: strict
project:
  name: "B"
  settings: {{ width: 40, height: 40, fps: 30, duration: 1s, background: "#202020" }}
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: base
            type: rect
            position: [0, 0]
            size: [40, 40]
            style: {{ fill: "#804020" }}
          - id: top
            type: rect
            position: [0, 0]
            size: [40, 40]
            blend_mode: {mode}
            style: {{ fill: "#4080c0" }}
"##
        )
    };
    let modes = [
        "normal",
        "multiply",
        "screen",
        "overlay",
        "darken",
        "lighten",
        "add",
        "subtract",
        "difference",
        "exclusion",
        "hard-light",
        "soft-light",
        "color-dodge",
        "color-burn",
    ];
    let mut seen = Vec::new();
    for mode in modes {
        let image = render(&make(mode), 0.0);
        let px = image.get_pixel(20, 20).0;
        let key = (px[0], px[1], px[2]);
        // Every mode must be a valid, deterministic colour.
        assert!(image.pixels().any(|p| p.0[3] == 255), "{mode} rendered");
        seen.push((mode, key));
    }
    // At least 10 distinct results: the modes are genuinely different maths.
    let distinct: std::collections::HashSet<_> = seen.iter().map(|(_, c)| *c).collect();
    assert!(
        distinct.len() >= 10,
        "expected many distinct blend results, got {distinct:?}"
    );
}

#[test]
fn child_position_animation_uses_local_space() {
    // REGRESSION: a child's `position.x` expression was evaluated against the
    // world position, so authoring `-48 + ...` teleported the feature to
    // x = -48 (off-canvas). Children must animate in local space.
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Child anim"
  settings: { width: 300, height: 300, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: parent
            type: group
            position: [150, 150]
          - id: child
            type: rect
            parent: parent
            anchor: center
            position: [0, 0]
            size: [40, 40]
            style: { fill: "#00ff00" }
            animations:
              - property: position.x
                expression: "0 + 40 * sin(time * 1.5)"
                start: 0s
                duration: 1s
"##;
    // At t=0 the sine term is 0, so the child must sit exactly on the parent.
    let at_zero = ink_centroid(&render(src, 0.0), [0, 0, 0]).unwrap();
    assert!(
        (at_zero.0 - 150.0).abs() < 3.0 && (at_zero.1 - 150.0).abs() < 3.0,
        "child should start at the parent origin (150,150), got {at_zero:?}"
    );
    // A quarter second in: 40*sin(0.25*1.5) = 14.6px right of the parent.
    // The point is that it moves *relative to the parent*, not to x=14 on the
    // canvas (which is what the world-space bug produced).
    let at_quarter = ink_centroid(&render(src, 0.25), [0, 0, 0]).unwrap();
    assert!(
        (at_quarter.0 - 164.6).abs() < 4.0,
        "child should shift ~14.6px right of the parent, got {at_quarter:?}"
    );
    assert!(
        (at_quarter.1 - 150.0).abs() < 3.0,
        "child must stay on the parent's row, got {at_quarter:?}"
    );
}

#[test]
fn child_expression_animation_is_not_offcanvas() {
    // The concrete symptom: an eye authored at local x=-48 rendered nothing
    // because the expression replaced the world x with -48.
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Offcanvas"
  settings: { width: 200, height: 200, fps: 30, duration: 1s, background: "#000000" }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: head
            type: group
            position: [100, 100]
          - id: pupil
            type: circle
            parent: head
            anchor: center
            position: [-48, 0]
            size: [20, 20]
            style: { fill: "#ffffff" }
            animations:
              - property: position.x
                expression: "-48 + 3 * sin(time)"
                start: 0s
                duration: 1s
"##;
    let image = render(src, 0.0);
    let white = image.pixels().filter(|p| p.0[0] > 200).count();
    assert!(
        white > 100,
        "child at local x=-48 must still render, got {white} px"
    );
    let c = ink_centroid(&image, [0, 0, 0]).unwrap();
    assert!(
        (c.0 - 52.0).abs() < 4.0,
        "child should be 48px left of the parent (x~52), got {c:?}"
    );
}

const TEXT_ANCHOR_SCENE: &str = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Text anchor"
  settings: { width: 400, height: 200, fps: 30, duration: 1s, background: "#000000" }
assets:
  f: { type: font, src: "assets/DejaVuSans-Bold.ttf" }
fonts:
  - { family: "DejaVu Sans", weight: 700, asset: f }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: label
            type: text
            anchor: center
            position: [200, 100]
            text: "CENTER ME"
            style:
              font_family: "DejaVu Sans"
              font_weight: 700
              font_size: 24
              color: "#ffffff"
              align: center
"##;

#[test]
fn centred_text_without_size_anchors_to_measured_glyphs() {
    // REGRESSION: text objects get a placeholder 160x100 box when no `size` is
    // authored. Anchoring `center` against that phantom box pushed the label
    // ~50px above its declared position (the title sat above its badge).
    let project = compile(TEXT_ANCHOR_SCENE);
    let comp = project.composition(None).unwrap();
    // The asset path resolves against the crate root for tests.
    let mut cache = AssetCache::new();
    let image = render_composition_image(comp, 0.0, &mut cache).unwrap();
    let bright = image
        .pixels()
        .filter(|p| p.0[0] > 150 && p.0[1] > 150 && p.0[2] > 150)
        .count();
    assert!(bright > 100, "text must render, got {bright} px");
    let ys: Vec<u32> = image
        .enumerate_pixels()
        .filter(|(_, _, p)| p.0[0] > 150)
        .map(|(_, y, _)| y)
        .collect();
    let centre = (ys.iter().min().unwrap() + ys.iter().max().unwrap()) as f64 / 2.0;
    assert!(
        (centre - 100.0).abs() < 8.0,
        "centred text should sit on y=100, got {centre}"
    );
}

#[test]
fn text_in_authored_box_is_vertically_centred() {
    // A caption with an explicit tall box must centre its lines inside the box
    // rather than hugging the top edge.
    let src = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Box centred"
  settings: { width: 400, height: 300, fps: 30, duration: 1s, background: "#000000" }
assets:
  f: { type: font, src: "assets/DejaVuSans-Bold.ttf" }
fonts:
  - { family: "DejaVu Sans", weight: 700, asset: f }
default_composition: main
compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: caption
            type: text
            anchor: center
            position: [200, 150]
            size: [360, 120]
            text: "Centred caption"
            style:
              font_family: "DejaVu Sans"
              font_weight: 700
              font_size: 28
              color: "#ffffff"
              align: center
              wrap: true
              max_width: 360
"##;
    let project = compile(src);
    let comp = project.composition(None).unwrap();
    let mut cache = AssetCache::new();
    let image = render_composition_image(comp, 0.0, &mut cache).unwrap();
    let ys: Vec<u32> = image
        .enumerate_pixels()
        .filter(|(_, _, p)| p.0[0] > 150)
        .map(|(_, y, _)| y)
        .collect();
    assert!(!ys.is_empty(), "caption must render");
    let centre = (ys.iter().min().unwrap() + ys.iter().max().unwrap()) as f64 / 2.0;
    assert!(
        (centre - 150.0).abs() < 14.0,
        "caption should centre on y=150 inside its 120px box, got {centre}"
    );
}
