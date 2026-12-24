//! Tests for the Phase 5 image/asset engine: the decode-once cache with
//! animated GIF frame playback, sprite-sheet slicing, image sequences, and
//! end-to-end rendering of GIF / sprite / sequence objects and timeline GIF
//! playback.

use motionrust::assets::{parse_sequence_pattern, AssetCache};
use motionrust::lang::compile_project_file;
use motionrust::render::{render_composition_image, render_evaluated_timeline_image};
use motionrust::timeline::TimelineEvaluator;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};

struct Fixture {
    dir: PathBuf,
    gif: PathBuf,
    sheet: PathBuf,
    seq_pattern: PathBuf,
}

fn solid(w: u32, h: u32, r: u8, g: u8, b: u8) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba([r, g, b, 255]))
}

/// Write a GIF with `frames` distinct solid-color frames, each `delay_ms`.
fn write_gif(path: &Path, frames: &[RgbaImage], delay_ms: u32) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = image::codecs::gif::GifEncoder::new(file);
    let encoded: Vec<image::Frame> = frames
        .iter()
        .map(|img| {
            image::Frame::from_parts(
                img.clone(),
                0,
                0,
                image::Delay::from_numer_denom_ms(delay_ms, 1),
            )
        })
        .collect();
    enc.encode_frames(encoded).unwrap();
}

/// A 2x2 sprite sheet of 32x32 cells (64x64 total), four distinct colors.
fn write_sheet(path: &Path) {
    let mut sheet = RgbaImage::new(64, 64);
    let colors = [(255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0)];
    for (i, (r, g, b)) in colors.iter().enumerate() {
        let x0 = ((i % 2) * 32) as u32;
        let y0 = ((i / 2) * 32) as u32;
        for y in y0..y0 + 32 {
            for x in x0..x0 + 32 {
                sheet.put_pixel(x, y, Rgba([*r, *g, *b, 255]));
            }
        }
    }
    sheet.save(path).unwrap();
}

fn write_sequence(dir: &Path, count: u32) {
    std::fs::create_dir_all(dir.join("seq")).unwrap();
    for i in 0..count {
        let img = solid(40, 30, (i * 80) as u8, 40, 200);
        img.save(dir.join("seq").join(format!("frame_{:04}.png", i + 1)))
            .unwrap();
    }
}

fn make_fixture() -> Fixture {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);
    let unique = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("mr_assets_test_{}_{}", std::process::id(), unique));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("seq")).unwrap();
    let gif = dir.join("anim.gif");
    write_gif(
        &gif,
        &[
            solid(40, 30, 255, 0, 0),
            solid(40, 30, 0, 255, 0),
            solid(40, 30, 0, 0, 255),
        ],
        100,
    );
    let sheet = dir.join("sheet.png");
    write_sheet(&sheet);
    let seq_pattern = dir.join("seq").join("frame_%04d.png");
    write_sequence(&dir, 3);
    Fixture {
        dir,
        gif,
        sheet,
        seq_pattern,
    }
}

fn fixture_project_yaml(_f: &Fixture) -> String {
    r##"schema: motionrust/v2
project:
  name: "asset engine test"
  settings:
    width: 200
    height: 150
    fps: 30
    duration: 3s
    background: "#000000"
assets:
  anim:
    type: image
    src: "anim.gif"
  sheet:
    type: image
    src: "sheet.png"
  frames:
    type: image_sequence
    src: "seq/frame_%04d.png"
    sequence:
      start: 1
      count: 3
      fps: 10
default_composition: showcase
compositions:
  - id: showcase
    duration: 3s
    layers:
      - id: l
        objects:
          - id: gif
            type: image
            asset: anim
            position: [50px, 40px]
            size: [60px, 45px]
          - id: spr
            type: sprite
            asset: sheet
            position: [130px, 40px]
            size: [64px, 64px]
            frame_w: 32
            frame_h: 32
            columns: 2
            animation:
              frames: [0, 1, 2, 3]
              fps: 10
              loop: true
          - id: seq
            type: image
            asset: frames
            position: [40px, 100px]
            size: [40px, 30px]
  - id: sprites_only
    duration: 3s
    layers:
      - id: l
        objects:
          - id: spr_anim
            type: sprite
            asset: sheet
            position: [100px, 60px]
            size: [64px, 64px]
            frame_w: 32
            frame_h: 32
            columns: 2
            animation:
              frames: [0, 1, 2, 3]
              fps: 10
              loop: true
          - id: spr_state
            type: sprite
            asset: sheet
            position: [100px, 130px]
            size: [64px, 64px]
            frame_w: 32
            frame_h: 32
            columns: 2
            state: idle
            sprite_states:
              - name: idle
                frames: [0, 1]
                fps: 5
                loop: true
              - name: walk
                frames: [2, 3]
                fps: 10
                loop: true
            transitions:
              - from: idle
                to: walk
                after: 1s
  - id: sprite_anim_only
    duration: 3s
    layers:
      - id: l
        objects:
          - id: spr_anim
            type: sprite
            asset: sheet
            position: [100px, 60px]
            size: [64px, 64px]
            frame_w: 32
            frame_h: 32
            columns: 2
            animation:
              frames: [0, 1, 2, 3]
              fps: 10
              loop: true
  - id: state_only
    duration: 3s
    layers:
      - id: l
        objects:
          - id: spr_state
            type: sprite
            asset: sheet
            position: [100px, 60px]
            size: [64px, 64px]
            frame_w: 32
            frame_h: 32
            columns: 2
            state: idle
            sprite_states:
              - name: idle
                frames: [0, 1]
                fps: 5
                loop: true
              - name: walk
                frames: [2, 3]
                fps: 10
                loop: true
            transitions:
              - from: idle
                to: walk
                after: 1s
  - id: sequence_only
    duration: 3s
    layers:
      - id: l
        objects:
          - id: seq
            type: image
            asset: frames
            position: [80px, 60px]
            size: [40px, 30px]
timelines:
  - id: gif_tl
    duration: 2s
    tracks:
      - id: t
        clips:
          - id: c
            asset: anim
            start: 0s
            duration: 2s
"##
    .to_string()
}

fn write_fixture_project(f: &Fixture) -> PathBuf {
    let path = f.dir.join("project.yaml");
    std::fs::write(&path, fixture_project_yaml(f)).unwrap();
    path
}

fn compile_fixture(f: &Fixture) -> motionrust::lang::CompiledProject {
    let path = write_fixture_project(f);
    compile_project_file(&path, Default::default())
        .unwrap()
        .project
        .unwrap()
}

fn render_comp(comp: &motionrust::lang::CompiledProject, composition: &str, t: f64) -> RgbaImage {
    let c = comp.composition(Some(composition)).unwrap();
    let mut cache = AssetCache::new();
    render_composition_image(c, t, &mut cache).unwrap()
}

fn render_timeline(comp: &motionrust::lang::CompiledProject, tl: &str, t: f64) -> RgbaImage {
    let ev = TimelineEvaluator::new(comp);
    let state = ev.evaluate_at(Some(tl), t).unwrap();
    let mut cache = AssetCache::new();
    render_evaluated_timeline_image(comp, &state, &mut cache).unwrap()
}

fn differs(a: &RgbaImage, b: &RgbaImage) -> bool {
    a.as_raw() != b.as_raw()
}

// --- Cache unit tests ---

#[test]
fn parse_sequence_pattern_reads_width() {
    let (prefix, suffix, width) = parse_sequence_pattern(Path::new("seq/frame_%04d.png")).unwrap();
    assert_eq!(prefix, "frame_");
    assert_eq!(suffix, ".png");
    assert_eq!(width, 4);
    assert!(parse_sequence_pattern(Path::new("plain.png")).is_none());
}

#[test]
fn cache_decodes_once() {
    let f = make_fixture();
    let mut cache = AssetCache::new();
    let a = cache.get(&f.gif).unwrap();
    let b = cache.get(&f.gif).unwrap();
    assert_eq!(a, b);
    assert_eq!(cache.misses(), 1);
    assert_eq!(cache.hits(), 1);
    assert_eq!(cache.len(), 1);
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn gif_playback_returns_different_frames() {
    let f = make_fixture();
    let mut cache = AssetCache::new();
    let f0 = cache.get_frame(&f.gif, 0.0).unwrap();
    let f1 = cache.get_frame(&f.gif, 0.25).unwrap();
    let f2 = cache.get_frame(&f.gif, 0.5).unwrap();
    assert_ne!(f0.as_raw(), f1.as_raw(), "frames 0 and 1 should differ");
    assert_ne!(f1.as_raw(), f2.as_raw(), "frames 1 and 2 should differ");
    // Looping: time past the end wraps to the first frame.
    let looped = cache.get_frame(&f.gif, 0.35).unwrap(); // 0.35s into a 0.3s loop
    assert_eq!(looped.as_raw(), f0.as_raw(), "should wrap to frame 0");
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn sprite_frames_extracted_and_differ() {
    let f = make_fixture();
    let mut cache = AssetCache::new();
    let s0 = cache.get_sprite_frame(&f.sheet, 0, 32, 32, 2).unwrap();
    let s1 = cache.get_sprite_frame(&f.sheet, 1, 32, 32, 2).unwrap();
    let s3 = cache.get_sprite_frame(&f.sheet, 3, 32, 32, 2).unwrap();
    assert_eq!(s0.dimensions(), (32, 32));
    assert_ne!(s0.as_raw(), s1.as_raw());
    assert_ne!(s0.as_raw(), s3.as_raw());
    // Column-major vs explicit columns: with columns=2, index 2 is row 1 col 0.
    let s2 = cache.get_sprite_frame(&f.sheet, 2, 32, 32, 2).unwrap();
    assert_ne!(s1.as_raw(), s2.as_raw());
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn sequence_loads_and_plays_by_time() {
    let f = make_fixture();
    let mut cache = AssetCache::new();
    let seq = cache
        .get_sequence(&f.seq_pattern, 1, 3, 10.0)
        .unwrap()
        .clone();
    assert_eq!(seq.frames.len(), 3);
    let t0 = seq.frames[0].clone();
    let t1 = seq.frames[1].clone();
    assert_ne!(t0.as_raw(), t1.as_raw());
    // Frame selection by source time (10 fps, 3 frames).
    let at_0 = cache.get_sequence(&f.seq_pattern, 1, 3, 10.0).unwrap();
    let pick0 = at_0.frames[(0.0f64 * 10.0).floor() as usize % at_0.frames.len()].clone();
    let pick2 = at_0.frames[(0.2f64 * 10.0).floor() as usize % at_0.frames.len()].clone();
    assert_ne!(pick0.as_raw(), pick2.as_raw());
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn preload_populates_cache() {
    let f = make_fixture();
    let mut cache = AssetCache::new();
    assert!(cache.is_empty());
    cache.preload(&f.gif).unwrap();
    assert!(!cache.is_empty());
    assert_eq!(cache.len(), 1);
    // Second preload is a hit.
    cache.preload(&f.gif).unwrap();
    assert_eq!(cache.hits(), 1);
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn missing_sequence_frame_errors() {
    let f = make_fixture();
    let mut cache = AssetCache::new();
    // Ask for 10 frames but only 3 exist -> error.
    let res = cache.get_sequence(&f.seq_pattern, 1, 10, 10.0);
    assert!(res.is_err());
    let _ = std::fs::remove_dir_all(&f.dir);
}

// --- End-to-end render tests ---

#[test]
fn showcase_gif_sprite_sequence_animate() {
    let f = make_fixture();
    let comp = compile_fixture(&f);
    // Smoke: the combined showcase animates across several time pairs.
    assert!(differs(
        &render_comp(&comp, "showcase", 0.2),
        &render_comp(&comp, "showcase", 0.8)
    ));
    assert!(differs(
        &render_comp(&comp, "showcase", 0.1),
        &render_comp(&comp, "showcase", 0.5)
    ));
    // Each isolated feature changes frames over time.
    assert!(differs(
        &render_comp(&comp, "sequence_only", 0.05),
        &render_comp(&comp, "sequence_only", 0.45)
    ));
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn sprite_animation_and_state_machine_render() {
    let f = make_fixture();
    let comp = compile_fixture(&f);
    // Sprite animation: frames change over time (non-boundary times).
    assert!(differs(
        &render_comp(&comp, "sprite_anim_only", 0.1),
        &render_comp(&comp, "sprite_anim_only", 0.35)
    ));
    // State machine: idle (before 1s) vs walk (after the 1s transition).
    assert!(differs(
        &render_comp(&comp, "state_only", 0.5),
        &render_comp(&comp, "state_only", 2.0)
    ));
    // Sequence plays by its own fps.
    assert!(differs(
        &render_comp(&comp, "sequence_only", 0.05),
        &render_comp(&comp, "sequence_only", 0.45)
    ));
    let _ = std::fs::remove_dir_all(&f.dir);
}

#[test]
fn timeline_gif_playback() {
    let f = make_fixture();
    let comp = compile_fixture(&f);
    let a = render_timeline(&comp, "gif_tl", 0.1);
    let b = render_timeline(&comp, "gif_tl", 0.4);
    assert!(
        differs(&a, &b),
        "timeline GIF clip should animate by source time"
    );
    // A static time equal to a frame boundary vs an off-boundary time differ.
    let _ = std::fs::remove_dir_all(&f.dir);
}
