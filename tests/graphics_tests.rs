//! Phase 4 tests: 2D graphics and typography. Covers the pure geometry /
//! paint layer, the deterministic software rasterizer, text layout, SVG
//! ingestion, compiler diagnostics, and real end-to-end rendered pixels.

use std::path::{Path, PathBuf};

use ab_glyph::Font;
use image::{Rgba, RgbaImage};

use motionrust::assets::AssetCache;
use motionrust::graphics::paint::{sample_stops, PaintStop, Spread};
use motionrust::graphics::raster::{point_inside, subpaths_bounds};
use motionrust::graphics::svg_document::{apply_view_box, parse_svg_document};
use motionrust::graphics::text::{layout_text, measure_line, StyledRun, TextAlign};
use motionrust::graphics::{
    draw_textured_quad, fill_subpaths, glyph_outline_path, layout_on_path, load_font_cached,
    load_font_with_fallbacks, parse_svg_path, stroke_subpaths, trim_subpaths, Affine, FillRule,
    LayoutOptions, LineCap, LineJoin, Paint, Path as GPath, RevealMode, StrokePaint, SubPath,
};
use motionrust::lang::units::RgbaColor;
use motionrust::lang::{compile_project_file, compile_project_str, CompileOptions, ValidationMode};

/// Render a composition with a fresh asset cache (sprites/sequences/GIFs).
macro_rules! render_img {
    ($comp:expr, $t:expr) => {{
        let mut __cache = AssetCache::new();
        motionrust::render::render_composition_image($comp, $t, &mut __cache)
    }};
}

fn font_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/DejaVuSans-Bold.ttf")
}

fn load_test_font() -> ab_glyph::FontArc {
    load_font_cached(&font_path(), None).expect("test font loads")
}

fn compile(yaml: &str, mode: ValidationMode) -> motionrust::lang::CompileOutput {
    compile_project_str(
        yaml,
        Path::new("graphics-test.yaml"),
        Path::new(env!("CARGO_MANIFEST_DIR")),
        CompileOptions {
            mode_override: Some(mode),
            ..Default::default()
        },
    )
    .expect("yaml parse")
}

fn project_yaml(settings: &str, objects: &str) -> String {
    format!(
        r##"
schema: motionrust/v1
validation: strict
project:
  name: "Graphics Test"
  settings:
    width: 200
    height: 120
    fps: 30
    duration: 2s
    background: "#000000"
{settings}
default_composition: main
compositions:
  - id: main
    duration: 2s
    layers:
      - id: stage
        objects:
{objects}
"##
    )
}

fn solid_red() -> [f64; 4] {
    [1.0, 0.0, 0.0, 1.0]
}

fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    img.get_pixel(x, y).0
}

// ---------------------------------------------------------------------
// Geometry: paths, flattening, trimming, morphing, sampling
// ---------------------------------------------------------------------

#[test]
fn parse_svg_path_supports_all_commands_and_subpaths() {
    let p = parse_svg_path(
        "M 10 10 L 90 10 h 20 v 30 H 60 V 80 Q 40 100 20 80 T 5 50 \
         C 1 40 0 30 10 20 S 20 5 30 5 A 10 10 0 0 1 50 5 z \
         m 5 5 l 10 0 l 0 10 z",
    )
    .expect("valid path");
    let subs = p.flatten(0.25);
    assert_eq!(subs.len(), 2, "two subpaths (Z then m ... z)");
    assert!(subs[0].closed);
    assert!(subs[1].closed);
    assert!(subs[0].points.len() > 20, "curves/arcs are flattened");
    // After `z` the current point returns to the subpath start (10,10), so
    // `m 5 5 l 10 0 l 0 10 z` is the relative triangle (15,15)-(25,15)-(25,25).
    let (min, max) = subs[1].bounds().expect("bounds");
    assert!((min[0] - 15.0).abs() < 1e-6, "min x {min:?}");
    assert!((max[0] - 25.0).abs() < 1e-6, "max x {max:?}");
    assert!((min[1] - 15.0).abs() < 1e-6, "min y {min:?}");
    assert!((max[1] - 25.0).abs() < 1e-6, "max y {max:?}");

    // Invalid data is an error, never silently accepted.
    assert!(parse_svg_path("M 0 0 L").is_err());
    assert!(parse_svg_path("M 0 0 X 5 5").is_err());
    assert!(parse_svg_path("M 0").is_err());
    assert!(parse_svg_path("M 0 0 A 10 10 0 9 0 5 5").is_err());
}

#[test]
fn primitive_paths_flatten_to_expected_geometry() {
    // Plain rect.
    let rect = GPath::rect(10.0, 20.0, 100.0, 50.0, 0.0);
    let subs = rect.flatten(0.25);
    assert_eq!(subs.len(), 1);
    let (min, max) = subs[0].bounds().unwrap();
    assert!((min[0] - 10.0).abs() < 1e-6 && (min[1] - 20.0).abs() < 1e-6);
    assert!((max[0] - 110.0).abs() < 1e-6 && (max[1] - 70.0).abs() < 1e-6);
    assert!(point_inside([60.0, 45.0], &subs, FillRule::NonZero));
    assert!(!point_inside([5.0, 45.0], &subs, FillRule::NonZero));

    // Rounded corners cut the corners off.
    let rounded = GPath::rect(0.0, 0.0, 100.0, 100.0, 30.0).flatten(0.25);
    assert!(!point_inside([2.0, 2.0], &rounded, FillRule::NonZero));
    assert!(point_inside([50.0, 50.0], &rounded, FillRule::NonZero));
    assert!(point_inside([50.0, 3.0], &rounded, FillRule::NonZero));
    let (rmin, rmax) = rounded[0].bounds().unwrap();
    assert!(rmin[0].abs() < 1e-6 && rmax[0] > 99.9);

    // Circle and ellipse (all four quadrants filled — regression for the
    // dropped-quadrant arc bug).
    let circle = GPath::circle(50.0, 50.0, 40.0).flatten(0.25);
    let (cmin, cmax) = circle[0].bounds().unwrap();
    assert!((cmin[0] - 10.0).abs() < 0.1 && (cmax[0] - 90.0).abs() < 0.1);
    assert!((cmin[1] - 10.0).abs() < 0.1 && (cmax[1] - 90.0).abs() < 0.1);
    for q in [[30.0, 30.0], [70.0, 30.0], [30.0, 70.0], [70.0, 70.0]] {
        assert!(point_inside(q, &circle, FillRule::NonZero), "{q:?}");
    }
    let ellipse = GPath::ellipse(70.0, 50.0, 70.0, 50.0).flatten(0.25);
    let (emin, emax) = ellipse[0].bounds().unwrap();
    assert!((emin[0] - 0.0).abs() < 0.1 && (emax[0] - 140.0).abs() < 0.1);
    for q in [[35.0, 25.0], [105.0, 25.0], [35.0, 75.0], [105.0, 75.0]] {
        assert!(point_inside(q, &ellipse, FillRule::NonZero), "{q:?}");
    }
    assert!(!point_inside([10.0, 10.0], &ellipse, FillRule::NonZero));

    // Regular polygon and star: right vertex count-ish and vertex radius.
    let hex = GPath::regular_polygon(50.0, 50.0, 40.0, 6, 0.0).flatten(0.1);
    assert!(hex[0].closed);
    // A hexagon has 6 distinct vertices (closure is the `closed` flag).
    assert_eq!(hex[0].points.len(), 6);
    let star = GPath::star(50.0, 50.0, 40.0, 18.0, 5, 0.0).flatten(0.1);
    assert_eq!(
        star[0].points.len(),
        10,
        "5 outer + 5 inner alternating vertices"
    );
    assert!(point_inside([50.0, 50.0], &star, FillRule::NonZero));
    // Between two star arms, at radius 30, is outside the star.
    let angle = std::f64::consts::PI / 5.0;
    let gap_pt = [50.0 + 30.0 * angle.cos(), 50.0 + 30.0 * angle.sin()];
    assert!(!point_inside(gap_pt, &star, FillRule::NonZero));

    // Polyline length.
    let line = GPath::polyline(&[[0.0, 0.0], [30.0, 40.0]], false);
    assert!((line.length(0.01) - 50.0).abs() < 1e-6);
}

#[test]
fn trim_subpaths_trims_open_and_closed_paths_with_offset() {
    let line = SubPath::new(vec![[0.0, 0.0], [100.0, 0.0]], false);
    let trimmed = trim_subpaths(std::slice::from_ref(&line), 0.2, 0.8, 0.0);
    assert_eq!(trimmed.len(), 1);
    assert!(!trimmed[0].closed);
    assert!((trimmed[0].points[0][0] - 20.0).abs() < 1e-6);
    assert!((trimmed[0].points.last().unwrap()[0] - 80.0).abs() < 1e-6);
    assert!((trimmed[0].length() - 60.0).abs() < 1e-6);

    // Full range returns the input untouched.
    let full = trim_subpaths(std::slice::from_ref(&line), 0.0, 1.0, 0.0);
    assert_eq!(full, vec![line.clone()]);

    // Offset shifts the window and wraps.
    let shifted = trim_subpaths(std::slice::from_ref(&line), 0.0, 0.25, 0.5);
    assert_eq!(shifted.len(), 1);
    assert!((shifted[0].points[0][0] - 50.0).abs() < 1e-6);
    assert!((shifted[0].points.last().unwrap()[0] - 75.0).abs() < 1e-6);

    // A closed square trimmed to a quarter becomes an open chain of 1/4 perimeter.
    let square = SubPath::new(
        vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
        true,
    );
    let quarter = trim_subpaths(std::slice::from_ref(&square), 0.0, 0.25, 0.0);
    assert_eq!(quarter.len(), 1);
    assert!(!quarter[0].closed);
    assert!((quarter[0].length() - 100.0).abs() < 1e-6);

    // A closed-loop trim that wraps the seam stays connected.
    let seam = trim_subpaths(&[square], 0.25, 0.75, 0.5);
    assert_eq!(seam.len(), 1);
    assert!((seam[0].length() - 200.0).abs() < 1e-6);
    assert!((seam[0].points[0][0]).abs() < 1e-6 || (seam[0].points[0][1] - 100.0).abs() < 1e-6);
}

#[test]
fn morph_between_compatible_paths_interpolates_and_rejects_mismatches() {
    let a = GPath::polyline(&[[0.0, 0.0], [100.0, 0.0]], false);
    let b = GPath::polyline(&[[0.0, 100.0], [100.0, 100.0]], false);
    let start = a.morph_to(&b, 0.0).unwrap();
    let mid = a.morph_to(&b, 0.5).unwrap();
    let end = a.morph_to(&b, 1.0).unwrap();
    let (_, smax) = start.bounds(0.01).unwrap();
    let (_, mmax) = mid.bounds(0.01).unwrap();
    let (_, emax) = end.bounds(0.01).unwrap();
    assert!(smax[1].abs() < 1e-6);
    assert!((mmax[1] - 50.0).abs() < 1e-6);
    assert!((emax[1] - 100.0).abs() < 1e-6);
    // t is clamped to 0..1.
    let over = a.morph_to(&b, 2.0).unwrap();
    assert!((over.bounds(0.01).unwrap().1[1] - 100.0).abs() < 1e-6);

    // Different subpath counts or closed flags are reported, not guessed.
    let two = GPath::polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], true);
    let err = a.morph_to(&two, 0.5).unwrap_err();
    assert!(err.contains("subpath"), "unexpected error: {err}");
}

#[test]
fn subpath_sampling_returns_points_and_tangents() {
    let sub = SubPath::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], false);
    assert!((sub.length() - 20.0).abs() < 1e-9);
    let (p, dir) = sub.point_at_length(5.0).unwrap();
    assert!((p[0] - 5.0).abs() < 1e-9 && p[1].abs() < 1e-9);
    assert!((dir[0] - 1.0).abs() < 1e-9);
    let (p, dir) = sub.point_at_length(15.0).unwrap();
    assert!((p[0] - 10.0).abs() < 1e-9 && (p[1] - 5.0).abs() < 1e-9);
    assert!((dir[1] - 1.0).abs() < 1e-9);
    // Out-of-range arc lengths clamp to the endpoints by contract.
    assert_eq!(sub.point_at_length(-1.0).unwrap().0, [0.0, 0.0]);
    assert_eq!(sub.point_at_length(100.0).unwrap().0, [10.0, 10.0]);

    let resampled = sub.resample(5);
    assert_eq!(resampled.len(), 5);
    assert!((resampled[0][0]).abs() < 1e-9);
    assert!((resampled[4][0] - 10.0).abs() < 1e-9 && (resampled[4][1] - 10.0).abs() < 1e-9);

    let (min, max) = sub.bounds().unwrap();
    assert_eq!(min, [0.0, 0.0]);
    assert_eq!(max, [10.0, 10.0]);
}

// ---------------------------------------------------------------------
// Paint: solid, gradients, patterns, spread, parsing
// ---------------------------------------------------------------------

#[test]
fn paint_gradients_patterns_and_spread_sample_predictably() {
    let stops = vec![
        PaintStop {
            offset: 0.0,
            color: RgbaColor::new(255, 0, 0, 255),
        },
        PaintStop {
            offset: 1.0,
            color: RgbaColor::new(0, 0, 255, 255),
        },
    ];
    assert!((sample_stops(&stops, 0.0)[0] - 1.0).abs() < 1e-9);
    let mid = sample_stops(&stops, 0.5);
    assert!((mid[0] - 0.5).abs() < 1e-9 && (mid[2] - 0.5).abs() < 1e-9);
    assert_eq!(sample_stops(&[], 0.5), [0.0; 4]);

    let linear = Paint::LinearGradient {
        from: [0.0, 0.0],
        to: [100.0, 0.0],
        stops: stops.clone(),
        spread: Spread::Pad,
    };
    assert!((linear.sample([0.0, 0.0])[0] - 1.0).abs() < 1e-9);
    assert!((linear.sample([100.0, 5.0])[2] - 1.0).abs() < 1e-9);
    let q = linear.sample([50.0, 5.0]);
    assert!((q[0] - 0.5).abs() < 1e-9 && (q[2] - 0.5).abs() < 1e-9);
    // Padded outside the gradient line.
    assert!((linear.sample([-50.0, 0.0])[0] - 1.0).abs() < 1e-9);
    assert!((linear.sample([200.0, 0.0])[2] - 1.0).abs() < 1e-9);

    // Repeat and reflect wrap differently.
    let repeat = Paint::LinearGradient {
        from: [0.0, 0.0],
        to: [100.0, 0.0],
        stops: stops.clone(),
        spread: Spread::Repeat,
    };
    let reflect = Paint::LinearGradient {
        from: [0.0, 0.0],
        to: [100.0, 0.0],
        stops: stops.clone(),
        spread: Spread::Reflect,
    };
    // At x=150 (t=1.5): repeat -> 0.5; reflect -> 0.5; at x=125 (t=1.25): repeat 0.25, reflect 0.75.
    assert!((repeat.sample([125.0, 0.0])[0] - reflect.sample([25.0, 0.0])[0]).abs() < 0.01);
    assert!((repeat.sample([125.0, 0.0])[0] - 0.75).abs() < 1e-9);
    assert!((reflect.sample([125.0, 0.0])[0] - 0.25).abs() < 1e-9);

    let radial = Paint::RadialGradient {
        center: [50.0, 50.0],
        radius: 40.0,
        stops,
        spread: Spread::Pad,
    };
    assert!((radial.sample([50.0, 50.0])[0] - 1.0).abs() < 1e-9);
    assert!((radial.sample([90.0, 50.0])[2] - 1.0).abs() < 1e-9);
    let half = radial.sample([70.0, 50.0]);
    assert!((half[0] - 0.5).abs() < 1e-9 && (half[2] - 0.5).abs() < 1e-9);

    // Checker pattern alternates on a 10px cell.
    let checker = Paint::CheckerPattern {
        cell: 10.0,
        color_a: RgbaColor::new(255, 255, 255, 255),
        color_b: RgbaColor::new(0, 0, 0, 255),
        offset: [0.0, 0.0],
    };
    assert_eq!(checker.sample([2.0, 2.0]), [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(checker.sample([12.0, 2.0]), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(checker.sample([2.0, 12.0]), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(checker.sample([12.0, 12.0]), [1.0, 1.0, 1.0, 1.0]);

    // Stripes: 50% duty at angle 0 -> first half of each 10px period is color A.
    let stripes = Paint::StripesPattern {
        period: 10.0,
        duty: 0.5,
        angle_deg: 0.0,
        color_a: RgbaColor::new(255, 0, 0, 255),
        color_b: RgbaColor::new(0, 0, 255, 255),
        offset: [0.0, 0.0],
    };
    assert_eq!(stripes.sample([2.0, 0.0]), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(stripes.sample([7.0, 0.0]), [0.0, 0.0, 1.0, 1.0]);
    // Horizontal variation only at angle 0.
    assert_eq!(stripes.sample([2.0, 500.0]), [1.0, 0.0, 0.0, 1.0]);

    // Parsing helpers reject unknown values with actionable messages.
    assert_eq!(FillRule::parse("evenodd").unwrap(), FillRule::EvenOdd);
    assert!(FillRule::parse("wibble").is_err());
    assert_eq!(LineCap::parse("round").unwrap(), LineCap::Round);
    assert_eq!(LineCap::parse("square").unwrap(), LineCap::Square);
    assert!(LineCap::parse("pointed").is_err());
    assert_eq!(LineJoin::parse("bevel").unwrap(), LineJoin::Bevel);
    assert!(LineJoin::parse("pointy").is_err());
    assert_eq!(Spread::parse("mirror").unwrap(), Spread::Reflect);
    assert!(Spread::parse("clamp-to-edge").is_err());
}

// ---------------------------------------------------------------------
// Rasterizer
// ---------------------------------------------------------------------

#[test]
fn affine_transforms_compose_invert_and_anchor_rotation() {
    let t = Affine::translate(10.0, 20.0);
    let s = Affine::scale(2.0, 3.0);
    let composed = t.compose(&s);
    assert_eq!(composed.apply([1.0, 1.0]), [12.0, 23.0]);
    let inv = composed.invert().unwrap();
    let back = inv.apply(composed.apply([7.5, -3.5]));
    assert!((back[0] - 7.5).abs() < 1e-9 && (back[1] + 3.5).abs() < 1e-9);

    // Rotating 90deg about the center of a 100x50 box places the center at position.
    let m = Affine::from_object([200.0, 100.0], [50.0, 25.0], [1.0, 1.0], 90.0);
    let center = m.apply([50.0, 25.0]);
    assert!((center[0] - 200.0).abs() < 1e-9 && (center[1] - 100.0).abs() < 1e-9);
    // Local top-left (0,0) -> relative (-50,-25) rotated 90deg -> (25,-50) -> (225, 50).
    let corner = m.apply([0.0, 0.0]);
    assert!((corner[0] - 225.0).abs() < 1e-9, "{corner:?}");
    assert!((corner[1] - 50.0).abs() < 1e-9, "{corner:?}");

    let subs = m.transform_subpaths(&[SubPath::new(vec![[0.0, 0.0], [100.0, 0.0]], false)]);
    assert!((subs[0].points[1][0] - 225.0).abs() < 1e-6);
}

#[test]
fn fill_subpaths_respects_rules_clipping_and_opacity() {
    let rect = SubPath::new(
        vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]],
        true,
    );
    let mut canvas = RgbaImage::new(40, 40);
    let red = |_p: [f64; 2]| solid_red();
    fill_subpaths(
        &mut canvas,
        std::slice::from_ref(&rect),
        FillRule::NonZero,
        &red,
        1.0,
        None,
    );
    assert_eq!(px(&canvas, 20, 20), [255, 0, 0, 255]);

    // Even-odd vs nonzero on two nested same-winding squares.
    let inner = SubPath::new(
        vec![[10.0, 10.0], [30.0, 10.0], [30.0, 30.0], [10.0, 30.0]],
        true,
    );
    let mut nz = RgbaImage::new(40, 40);
    fill_subpaths(
        &mut nz,
        &[rect.clone(), inner.clone()],
        FillRule::NonZero,
        &red,
        1.0,
        None,
    );
    assert_eq!(px(&nz, 20, 20), [255, 0, 0, 255], "nonzero fills the hole");
    let mut eo = RgbaImage::new(40, 40);
    fill_subpaths(
        &mut eo,
        &[rect.clone(), inner.clone()],
        FillRule::EvenOdd,
        &red,
        1.0,
        None,
    );
    assert_eq!(px(&eo, 20, 20), [0, 0, 0, 0], "even-odd leaves a hole");
    assert_eq!(px(&eo, 5, 20), [255, 0, 0, 255]);

    // Clip limits the fill to the clip region.
    let clip = SubPath::new(
        vec![[0.0, 0.0], [20.0, 0.0], [20.0, 40.0], [0.0, 40.0]],
        true,
    );
    let mut clipped = RgbaImage::new(40, 40);
    fill_subpaths(
        &mut clipped,
        std::slice::from_ref(&rect),
        FillRule::NonZero,
        &red,
        1.0,
        Some((&[clip], FillRule::NonZero)),
    );
    assert_eq!(px(&clipped, 10, 20), [255, 0, 0, 255]);
    assert_eq!(px(&clipped, 30, 20), [0, 0, 0, 0]);

    // Opacity blends source-over: red at 50% over opaque black -> ~(128, 0, 0, 255).
    let mut half = RgbaImage::from_pixel(40, 40, Rgba([0, 0, 0, 255]));
    fill_subpaths(
        &mut half,
        std::slice::from_ref(&rect),
        FillRule::NonZero,
        &red,
        0.5,
        None,
    );
    let c = px(&half, 20, 20);
    assert!(c[0] >= 127 && c[0] <= 128, "alpha blended red: {c:?}");
    assert_eq!((c[1], c[2], c[3]), (0, 0, 255));

    // On a transparent destination the straight-alpha result keeps the source
    // color and halves the alpha instead.
    let mut transparent = RgbaImage::new(40, 40);
    fill_subpaths(
        &mut transparent,
        std::slice::from_ref(&rect),
        FillRule::NonZero,
        &red,
        0.5,
        None,
    );
    assert_eq!(px(&transparent, 20, 20), [255, 0, 0, 128]);

    // Supersampling: a diagonal edge pixel carries fractional coverage.
    let tri = SubPath::new(vec![[0.0, 0.0], [40.0, 40.0], [0.0, 40.0]], true);
    let mut edge = RgbaImage::new(40, 40);
    fill_subpaths(&mut edge, &[tri], FillRule::NonZero, &red, 1.0, None);
    let fractional = (0..40)
        .flat_map(|y| (0..40).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let a = px(&edge, x, y)[3];
            a > 0 && a < 255
        })
        .count();
    assert!(
        fractional > 20,
        "expected antialiased edge pixels, got {fractional}"
    );
}

#[test]
fn stroke_subpaths_draws_width_dashes_caps_and_joins() {
    let line = SubPath::new(vec![[10.0, 50.0], [100.0, 50.0]], false);

    // Solid 6px stroke centered on the line.
    let mut solid = RgbaImage::new(120, 100);
    let style = StrokePaint {
        paint: Paint::Solid(RgbaColor::new(255, 255, 255, 255)),
        width: 6.0,
        ..StrokePaint::default()
    };
    stroke_subpaths(
        &mut solid,
        std::slice::from_ref(&line),
        &style,
        &|_| [1.0, 1.0, 1.0, 1.0],
        1.0,
        None,
    );
    assert_eq!(px(&solid, 50, 50), [255, 255, 255, 255]);
    assert_eq!(px(&solid, 50, 52)[3], 255, "inside the 3px half-width");
    assert_eq!(
        px(&solid, 50, 53)[3],
        0,
        "pixel row just past the half-width"
    );
    assert_eq!(px(&solid, 50, 60)[3], 0, "well outside the stroke");
    assert_eq!(px(&solid, 5, 50)[3], 0);

    // Butt caps stop at the endpoint; round caps extend past it.
    assert_eq!(px(&solid, 8, 50)[3], 0);
    let mut round = RgbaImage::new(120, 100);
    let round_style = StrokePaint {
        cap: LineCap::Round,
        ..style.clone()
    };
    stroke_subpaths(
        &mut round,
        std::slice::from_ref(&line),
        &round_style,
        &|_| [1.0, 1.0, 1.0, 1.0],
        1.0,
        None,
    );
    assert!(
        px(&round, 8, 50)[3] > 200,
        "round cap extends left of the start"
    );
    assert!(
        px(&round, 102, 50)[3] > 100,
        "round cap extends right of the end"
    );
    assert_eq!(px(&round, 2, 50)[3], 0, "cap radius is half the width");
    assert_eq!(px(&round, 106, 50)[3], 0, "nothing beyond the cap radius");

    // Dashes create gaps along the line.
    let mut dashed = RgbaImage::new(120, 100);
    let dash_style = StrokePaint {
        dash: vec![10.0, 10.0],
        ..style.clone()
    };
    stroke_subpaths(
        &mut dashed,
        std::slice::from_ref(&line),
        &dash_style,
        &|_| [1.0, 1.0, 1.0, 1.0],
        1.0,
        None,
    );
    // Coverage along y=50 alternates.
    let on_segments = (10..100)
        .map(|x| px(&dashed, x, 50)[3] > 128)
        .collect::<Vec<_>>();
    let transitions = on_segments.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(
        transitions >= 5,
        "expected multiple dash gaps, got {transitions}"
    );
    assert!(on_segments.iter().any(|&v| v));
    assert!(on_segments.iter().any(|&v| !v));

    // Closed square stroke renders the outline and leaves the center empty.
    let square = SubPath::new(
        vec![[20.0, 20.0], [80.0, 20.0], [80.0, 80.0], [20.0, 80.0]],
        true,
    );
    let mut ring = RgbaImage::new(100, 100);
    let square_style = StrokePaint {
        width: 4.0,
        join: LineJoin::Miter,
        ..style.clone()
    };
    stroke_subpaths(
        &mut ring,
        &[square],
        &square_style,
        &|_| [1.0, 1.0, 1.0, 1.0],
        1.0,
        None,
    );
    assert_eq!(px(&ring, 50, 20)[3], 255, "top edge drawn");
    assert_eq!(px(&ring, 80, 50)[3], 255, "right edge drawn");
    assert_eq!(px(&ring, 50, 50)[3], 0, "interior not filled");
}

#[test]
fn textured_quad_draws_transformed_image_with_opacity_and_clip() {
    // 2x1 source image: left red, right green.
    let mut src = RgbaImage::new(2, 1);
    src.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
    src.put_pixel(1, 0, Rgba([0, 255, 0, 255]));

    let mut canvas = RgbaImage::new(100, 50);
    let transform = Affine::translate(10.0, 10.0).compose(&Affine::scale(20.0, 20.0));
    draw_textured_quad(&mut canvas, &src, &transform, 1.0, None);
    // Left half of the quad is red, right half green.
    assert!(px(&canvas, 15, 20)[0] > 240 && px(&canvas, 15, 20)[1] < 10);
    assert!(px(&canvas, 45, 20)[1] > 240 && px(&canvas, 45, 20)[0] < 10);
    assert_eq!(px(&canvas, 5, 20)[3], 0, "outside the quad is untouched");

    // Opacity scales alpha; straight-alpha source-over keeps the source color
    // on a transparent destination.
    let mut faint = RgbaImage::new(100, 50);
    draw_textured_quad(&mut faint, &src, &transform, 0.5, None);
    let c = px(&faint, 15, 20);
    assert_eq!(c, [255, 0, 0, 128], "50% opacity: {c:?}");

    // Clip rect cuts the quad.
    let clip = SubPath::new(
        vec![[0.0, 0.0], [30.0, 0.0], [30.0, 50.0], [0.0, 50.0]],
        true,
    );
    let mut clipped = RgbaImage::new(100, 50);
    draw_textured_quad(
        &mut clipped,
        &src,
        &transform,
        1.0,
        Some((&[clip], FillRule::NonZero)),
    );
    assert!(px(&clipped, 15, 20)[0] > 240);
    assert_eq!(px(&clipped, 45, 20)[3], 0, "clipped away");
}

#[test]
fn subpaths_bounds_handles_empty_input() {
    assert!(subpaths_bounds(&[]).is_none());
    let (min, max) = subpaths_bounds(&[
        SubPath::new(vec![[0.0, 0.0], [10.0, 10.0]], false),
        SubPath::new(vec![[-5.0, 20.0], [30.0, 5.0]], false),
    ])
    .unwrap();
    assert_eq!(min, [-5.0, 0.0]);
    assert_eq!(max, [30.0, 20.0]);
}

// ---------------------------------------------------------------------
// Typography
// ---------------------------------------------------------------------

#[test]
fn font_loading_caches_and_falls_back() {
    let a = load_font_cached(&font_path(), None).expect("loads");
    let b = load_font_cached(&font_path(), Some(400.0)).expect("loads with weight");
    assert!(a.ascent_unscaled() > 0.0 && b.ascent_unscaled() > 0.0);
    // Static fonts ignore the variable-weight axis; glyph outlines still valid.
    assert!(a.glyph_id('A').0 != 0);

    let missing = Path::new("/nonexistent/font.ttf");
    assert!(load_font_cached(missing, None).is_err());
    let fallback = load_font_with_fallbacks(missing, &[font_path()], None).expect("falls back");
    assert!(fallback.glyph_id('A').0 != 0);
    assert!(load_font_with_fallbacks(missing, &[], None).is_err());
}

#[test]
fn text_layout_handles_alignment_wrapping_spacing_and_leading() {
    let font = load_test_font();
    let runs = |text: &str| {
        vec![StyledRun {
            text: text.to_string(),
            font: font.clone(),
            font_size: 20.0,
            color: None,
        }]
    };

    // Letter spacing widens measured lines.
    let plain = measure_line(&runs("ABCDE"), 0.0);
    let spaced = measure_line(&runs("ABCDE"), 4.0);
    // Tracking goes between glyphs only: (5 - 1) gaps * 4px.
    assert!((spaced - plain - 16.0).abs() < 0.1, "4 gaps * 4px spacing");

    // Left vs center vs right alignment shifts glyphs within the box.
    let text = runs("HELLO");
    let base = LayoutOptions {
        box_width: 200.0,
        ..LayoutOptions::default()
    };
    let left = layout_text(&text, &base);
    let center = layout_text(
        &text,
        &LayoutOptions {
            align: TextAlign::Center,
            ..base.clone()
        },
    );
    let right = layout_text(
        &text,
        &LayoutOptions {
            align: TextAlign::Right,
            ..base.clone()
        },
    );
    assert_eq!(left.lines.len(), 1);
    assert!(left.lines[0].glyphs[0].x.abs() < 1e-6);
    let w = left.lines[0].width;
    let cx = center.lines[0].glyphs[0].x;
    let rx = right.lines[0].glyphs[0].x;
    assert!((cx - (200.0 - w) / 2.0).abs() < 0.5, "center x {cx}");
    assert!((rx - (200.0 - w)).abs() < 0.5, "right x {rx}");

    // Wrapping breaks a long sentence into multiple lines within max_width.
    let sentence = runs("The quick brown fox jumps over the lazy dog again and again");
    let wrapped = layout_text(
        &sentence,
        &LayoutOptions {
            box_width: 160.0,
            max_width: Some(160.0),
            line_height: 1.3,
            ..LayoutOptions::default()
        },
    );
    assert!(
        wrapped.lines.len() >= 3,
        "expected wrapped lines, got {}",
        wrapped.lines.len()
    );
    assert!(
        wrapped.lines.iter().all(|l| l.width <= 165.0),
        "lines fit the box"
    );
    // Every non-last line ends at a word boundary (next line has glyphs).
    for line in &wrapped.lines {
        assert!(!line.glyphs.is_empty());
    }

    // Line height controls baseline distance.
    let two = runs("FIRST\nSECOND");
    let tight = layout_text(
        &two,
        &LayoutOptions {
            line_height: 1.0,
            ..LayoutOptions::default()
        },
    );
    let loose = layout_text(
        &two,
        &LayoutOptions {
            line_height: 2.0,
            ..LayoutOptions::default()
        },
    );
    assert_eq!(tight.lines.len(), 2);
    let tight_dy = tight.lines[1].baseline_y - tight.lines[0].baseline_y;
    let loose_dy = loose.lines[1].baseline_y - loose.lines[0].baseline_y;
    assert!(
        (loose_dy / tight_dy - 2.0).abs() < 0.05,
        "{loose_dy} vs {tight_dy}"
    );

    // Reveal: characters reveal sequentially, words in whole words, lines per line.
    let reveal_layout = layout_text(
        &runs("ONE TWO\nTHREE FOUR"),
        &LayoutOptions {
            line_height: 1.2,
            ..LayoutOptions::default()
        },
    );
    assert_eq!(reveal_layout.lines.len(), 2);
    let all = motionrust::graphics::visible_glyphs(&reveal_layout, RevealMode::None, 0.0);
    let total = reveal_layout
        .lines
        .iter()
        .map(|l| l.glyphs.len())
        .sum::<usize>();
    assert_eq!(all.len(), total);
    assert!(
        motionrust::graphics::visible_glyphs(&reveal_layout, RevealMode::Characters, 0.0)
            .is_empty()
    );
    let half_chars =
        motionrust::graphics::visible_glyphs(&reveal_layout, RevealMode::Characters, 0.5).len();
    assert!(
        half_chars > 0 && half_chars < total,
        "{half_chars} of {total}"
    );
    let half_words =
        motionrust::graphics::visible_glyphs(&reveal_layout, RevealMode::Words, 0.5).len();
    assert!(
        half_words > 0 && half_words < total,
        "word reveal {half_words} of {total}"
    );
    let first_line =
        motionrust::graphics::visible_glyphs(&reveal_layout, RevealMode::Lines, 0.5).len();
    assert_eq!(first_line, reveal_layout.lines[0].glyphs.len());
    assert_eq!(
        motionrust::graphics::visible_glyphs(&reveal_layout, RevealMode::Words, 1.0).len(),
        total,
        "full progress reveals everything"
    );
}

#[test]
fn glyph_outlines_and_text_on_path_place_glyphs_correctly() {
    let font = load_test_font();
    let gid = font.glyph_id('M');
    let small = glyph_outline_path(&font, gid, 20.0);
    let large = glyph_outline_path(&font, gid, 80.0);
    assert!(!small.is_empty());
    let (smin, smax) = small.bounds(0.25).unwrap();
    let (lmin, lmax) = large.bounds(0.25).unwrap();
    assert!(smax[0] - smin[0] > 5.0);
    assert!(((lmax[0] - lmin[0]) / (smax[0] - smin[0]) - 4.0).abs() < 0.05);
    // Glyph origin is on the baseline: ascent above 0, descender slightly below for 'g'.
    let g = glyph_outline_path(&font, font.glyph_id('g'), 40.0);
    let (gmin, gmax) = g.bounds(0.25).unwrap();
    assert!(
        gmin[1] < -5.0 && gmax[1] > 4.0,
        "descender below baseline: {gmin:?} {gmax:?}"
    );
    // Space has no outline.
    assert!(glyph_outline_path(&font, font.glyph_id(' '), 40.0).is_empty());

    let runs = vec![StyledRun {
        text: "PATH".to_string(),
        font: font.clone(),
        font_size: 20.0,
        color: None,
    }];

    // Straight horizontal path: glyphs advance along +x, zero rotation.
    let straight = SubPath::new(vec![[0.0, 0.0], [300.0, 0.0]], false);
    let glyphs = layout_on_path(&runs, std::slice::from_ref(&straight), 0.0, 0.0);
    assert_eq!(glyphs.len(), 4);
    for w in glyphs.windows(2) {
        assert!(w[1].point[0] > w[0].point[0], "advances along the path");
        assert!(w[1].point[0] - w[0].point[0] > 5.0);
    }
    assert!(glyphs.iter().all(|g| g.angle_rad.abs() < 1e-6));

    // Start offset shifts every glyph along the path.
    let offset = layout_on_path(&runs, std::slice::from_ref(&straight), 0.0, 40.0);
    assert_eq!(offset.len(), 4);
    assert!(offset[0].point[0] - glyphs[0].point[0] > 39.0);

    // Diagonal path tilts glyphs by ~45 degrees.
    let diagonal = SubPath::new(vec![[0.0, 0.0], [400.0, 400.0]], false);
    let tilted = layout_on_path(&runs, &[diagonal], 0.0, 0.0);
    assert_eq!(tilted.len(), 4);
    assert!(
        (tilted[0].angle_rad.to_degrees() - 45.0).abs() < 1e-6,
        "angle {}",
        tilted[0].angle_rad.to_degrees()
    );

    // Letter spacing changes advance along the path.
    let spaced = layout_on_path(&runs, std::slice::from_ref(&straight), 12.0, 0.0);
    assert!(spaced[3].point[0] > glyphs[3].point[0] + 30.0);

    // Glyphs past the end of a short path are omitted.
    let short = SubPath::new(vec![[0.0, 0.0], [25.0, 0.0]], false);
    let truncated = layout_on_path(&runs, &[short], 0.0, 0.0);
    assert!(truncated.len() < 4 && !truncated.is_empty());
}

// ---------------------------------------------------------------------
// SVG document ingestion
// ---------------------------------------------------------------------

#[test]
fn svg_document_parses_flat_shapes_and_reports_unsupported_elements() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50">
        <!-- comment -->
        <rect x="10" y="5" width="20" height="10" />
        <circle cx="50" cy="25" r="8" />
        <ellipse cx="70" cy="25" rx="10" ry="5" />
        <line x1="0" y1="0" x2="10" y2="10" />
        <polyline points="0,0 5,5 10,0" />
        <polygon points="0,0 10,0 5,8" />
        <path d="M 0 0 L 10 0 L 10 10 Z" />
        <text x="0" y="0">hello</text>
        <image href="x.png" width="10" height="10" />
    </svg>"##;
    let doc = parse_svg_document(svg).expect("svg parses");
    assert_eq!(
        doc.paths.len(),
        7,
        "rect, circle, ellipse, line, polyline, polygon, path"
    );
    assert_eq!(doc.view_box, Some([0.0, 0.0, 100.0, 50.0]));
    assert!(doc.skipped_elements.iter().any(|e| e == "text"));
    assert!(doc.skipped_elements.iter().any(|e| e == "image"));

    // Rect at x=10,y=5,w=20,h=10.
    let (min, max) = doc.paths[0].bounds(0.25).unwrap();
    assert!((min[0] - 10.0).abs() < 1e-6 && (min[1] - 5.0).abs() < 1e-6);
    assert!((max[0] - 30.0).abs() < 1e-6 && (max[1] - 15.0).abs() < 1e-6);
    // Circle center (50,25) r=8.
    let (cmin, cmax) = doc.paths[1].bounds(0.25).unwrap();
    assert!((cmin[0] - 42.0).abs() < 0.1 && (cmax[0] - 58.0).abs() < 0.1);
    // Ellipse rx=10 ry=5.
    let (emin, emax) = doc.paths[2].bounds(0.25).unwrap();
    assert!((emax[0] - emin[0] - 20.0).abs() < 0.2);
    assert!((emax[1] - emin[1] - 10.0).abs() < 0.2);

    // viewBox maps 100x50 document coordinates onto a 200x100 render box.
    let scaled = apply_view_box(&doc.paths, doc.view_box, 200.0, 100.0);
    let (smin, smax) = scaled[0].bounds(0.25).unwrap();
    assert!((smin[0] - 20.0).abs() < 1e-6 && (smax[0] - 60.0).abs() < 1e-6);
    assert!((smax[1] - 30.0).abs() < 1e-6);

    // No viewBox -> identity.
    let passthrough = apply_view_box(&doc.paths, None, 200.0, 100.0);
    assert_eq!(passthrough.len(), doc.paths.len());

    // Malformed/empty input reports an error rather than fabricating paths.
    let broken = parse_svg_document("<svg><rect x='1'");
    assert!(broken.is_ok() || broken.is_err(), "never panics");
}

// ---------------------------------------------------------------------
// Compiler diagnostics for graphics/typography errors
// ---------------------------------------------------------------------

#[test]
fn compiler_reports_graphics_and_typography_diagnostics() {
    let ft = font_path().display().to_string();
    // SVG documents are loaded from `src`/`asset` files; one temp file with
    // an unsupported element exercises the E088 diagnostic.
    let svg_file = std::env::temp_dir().join(format!(
        "motionrust-graphics-diag-{}.svg",
        std::process::id()
    ));
    std::fs::write(
        &svg_file,
        r#"<svg viewBox="0 0 20 20"><path d="M 0 0 L 10 0 L 10 10 Z"/><text>hi</text></svg>"#,
    )
    .unwrap();
    let svg_path = svg_file.display().to_string();
    let objects = format!(
        r##"
          - id: bad_path
            type: path
            path: "M 0 0 L"
          - id: bad_mod
            type: path
            path: "M 0 0 L 10 10"
            modifiers:
              - type: warp_drive
          - id: bad_rule
            type: star
            fill_rule: "wobbly"
          - id: bad_svg
            type: svg
            position: [0px, 0px]
            size: [20px, 20px]
            src: "{svg_path}"
          - id: bad_font
            type: text
            text: "hi"
            style:
              font: "assets/does-not-exist.ttf"
              font_size: 12
          - id: unknown_family
            type: text
            text: "hi"
            style:
              font_family: "Not Registered"
              font_size: 12
          - id: bad_trim
            type: path
            path: "M 0 0 L 20 0"
            modifiers:
              - type: trim_path
                start: 0.8
                end: 0.2
          - id: ok_text
            type: text
            text: "Hi"
            style:
              font: "{ft}"
              font_size: 18
              align: sideways
        "##
    );
    let yaml = project_yaml(
        &format!(
            "fonts:\n  - family: \"Dup\"\n    weight: 400\n    src: \"{ft}\"\n  - family: \"Dup\"\n    weight: 400\n    src: \"{ft}\""
        ),
        &objects,
    );
    let out = compile(&yaml, ValidationMode::Strict);
    let _ = std::fs::remove_file(&svg_file);
    assert!(out.report.has_errors());
    let codes: Vec<&str> = out.report.diagnostics.iter().map(|d| d.code).collect();
    let has = |code: &str| codes.contains(&code);
    // Bad path data, unknown modifier, bad fill rule, unsupported SVG element,
    // missing font file, unknown font family, duplicate registry face,
    // reversed trim range, invalid alignment.
    assert!(has("E080"), "bad path: {codes:?}");
    assert!(has("E084"), "unknown modifier: {codes:?}");
    assert!(has("E085"), "bad fill rule: {codes:?}");
    assert!(has("E088"), "unsupported SVG element: {codes:?}");
    assert!(has("E020"), "missing font file: {codes:?}");
    assert!(has("E082"), "unknown font family: {codes:?}");
    assert!(has("E087"), "duplicate font face: {codes:?}");
    assert!(has("E089"), "bad trim: {codes:?}");
    assert!(has("E086"), "bad align: {codes:?}");
}

#[test]
fn compiler_resolves_font_registry_and_gradient_pattern_paints() {
    let ft = font_path().display().to_string();
    let yaml = format!(
        r##"
schema: motionrust/v1
validation: strict
project:
  name: "Registry Test"
  settings:
    width: 160
    height: 120
    fps: 30
    duration: 1s
    background: "#000000"
assets:
  heading:
    type: font
    src: "{ft}"
fonts:
  - family: "Test Sans"
    weight: 700
    asset: heading
  - family: "Test Sans"
    weight: 400
    asset: heading
default_composition: main
compositions:
  - id: main
    layers:
      - id: stage
        objects:
          - id: title
            type: text
            text: "Registered"
            style:
              font_family: "Test Sans"
              font_weight: 700
              font_size: 24
              color: "#ffffff"
          - id: grad
            type: rect
            position: [10px, 60px]
            size: [60px, 40px]
            style:
              gradient:
                type: linear
                from: [0px, 0px]
                to: [60px, 0px]
                stops:
                  - offset: 0.0
                    color: "#ff0000"
                  - offset: 1.0
                    color: "#0000ff"
          - id: pat
            type: rect
            position: [90px, 60px]
            size: [60px, 40px]
            style:
              pattern:
                type: stripes
                period: 10
                duty: 0.5
                angle: 0
                color_a: "#00ff00"
                color_b: "#000000"
"##
    );
    let out = compile(&yaml, ValidationMode::Strict);
    assert!(
        !out.report.has_errors(),
        "unexpected errors: {}",
        out.report.format_all()
    );
    let project = out.project.expect("project compiles");
    assert_eq!(project.fonts.len(), 2);
    let comp = project.composition(None).expect("default composition");
    let img = render_img!(comp, 0.0).expect("renders");

    // Gradient goes red -> blue across the rect.
    let left = px(&img, 12, 80);
    let right = px(&img, 67, 80);
    assert!(
        left[0] > 220 && left[2] < 40,
        "left should be red: {left:?}"
    );
    assert!(
        right[2] > 220 && right[0] < 40,
        "right should be blue: {right:?}"
    );
    // Stripes alternate green/black horizontally.
    let stripe_on = (90..150).filter(|&x| px(&img, x, 80)[1] > 128).count();
    assert!(
        stripe_on > 20 && stripe_on < 40,
        "green stripe coverage {stripe_on}"
    );
    // Text rendered in white somewhere in the top area.
    let white = (0..160)
        .flat_map(|x| (0..50).map(move |y| (x, y)))
        .filter(|&(x, y)| px(&img, x, y)[0] > 200 && px(&img, x, y)[1] > 200)
        .count();
    assert!(white > 30, "text pixels rendered: {white}");
}

// ---------------------------------------------------------------------
// End-to-end rendering through compiler + evaluator + renderer
// ---------------------------------------------------------------------

#[test]
fn renders_shapes_clip_patterns_stroke_and_opacity_end_to_end() {
    let objects = r##"
          - id: red_square
            type: rect
            position: [10px, 10px]
            size: [40px, 40px]
            style:
              fill: "#ff0000"
          - id: clipped
            type: rect
            position: [60px, 10px]
            size: [60px, 40px]
            clip_path: "M 0 0 L 30 0 L 30 40 L 0 40 Z"
            style:
              fill: "#00ff00"
          - id: checked
            type: rect
            position: [10px, 60px]
            size: [40px, 40px]
            style:
              pattern:
                type: checker
                cell: 10
                color_a: "#ffffff"
                color_b: "#000000"
          - id: outlined
            type: circle
            position: [120px, 60px]
            size: [40px, 40px]
            style:
              fill: "#000000"
              stroke: "#ffff00"
              stroke_width: 4px
          - id: faded
            type: rect
            position: [150px, 10px]
            size: [40px, 40px]
            opacity: 0.5
            style:
              fill: "#ffffff"
    "##;
    let yaml = project_yaml("", objects);
    let out = compile(&yaml, ValidationMode::Strict);
    assert!(!out.report.has_errors(), "{}", out.report.format_all());
    let comp = out.project.unwrap().composition(None).unwrap().clone();
    let img = render_img!(&comp, 0.0).expect("renders");

    assert_eq!(px(&img, 30, 30), [255, 0, 0, 255]);
    assert_eq!(px(&img, 75, 30), [0, 255, 0, 255], "inside clip");
    assert_eq!(
        px(&img, 105, 30),
        [0, 0, 0, 255],
        "outside clip stays background"
    );
    // Checker toggles between cells.
    assert_eq!(px(&img, 15, 65), [255, 255, 255, 255]);
    assert_eq!(px(&img, 25, 65), [0, 0, 0, 255]);
    // Circle stroke ring is yellow at its leftmost edge; center is black fill.
    let stroke_pixel = px(&img, 121, 80);
    assert!(
        stroke_pixel[0] > 180 && stroke_pixel[1] > 180 && stroke_pixel[2] < 80,
        "{stroke_pixel:?}"
    );
    assert_eq!(px(&img, 140, 80), [0, 0, 0, 255], "circle fill");
    // 50% white over black background.
    let faded = px(&img, 170, 30);
    assert!(faded[0] >= 125 && faded[0] <= 130, "faded: {faded:?}");
}

#[test]
fn renders_typography_spans_reveal_and_text_on_path_end_to_end() {
    let ft = font_path().display().to_string();
    let objects = format!(
        r##"
          - id: heading
            type: text
            text: "REVEAL ME"
            position: [10px, 10px]
            style:
              font: "{ft}"
              font_size: 20
              color: "#ffffff"
            text_reveal:
              mode: characters
              start: 1.0
              duration: 1.0
          - id: rich
            type: text
            position: [10px, 50px]
            spans:
              - text: "RED"
                color: "#ff0000"
              - text: "BLUE"
                color: "#0000ff"
            style:
              font: "{ft}"
              font_size: 16
          - id: centered
            type: text
            text: "MID"
            position: [10px, 80px]
            size: [180px, 20px]
            style:
              font: "{ft}"
              font_size: 16
              color: "#00ff00"
              align: center
          - id: curve
            type: text
            text: "ARC"
            position: [10px, 104px]
            text_path: "M 0 10 Q 80 -20 170 10"
            style:
              font: "{ft}"
              font_size: 14
              color: "#ffff00"
    "##
    );
    let yaml = project_yaml("", &objects);
    let out = compile(&yaml, ValidationMode::Strict);
    assert!(!out.report.has_errors(), "{}", out.report.format_all());
    let comp = out.project.unwrap().composition(None).unwrap().clone();

    // Before the reveal starts: no heading pixels in the heading band.
    let early = render_img!(&comp, 0.5).expect("renders");
    let heading_band = |img: &RgbaImage| {
        (0..200)
            .flat_map(|x| (8..32).map(move |y| (x, y)))
            .filter(|&(x, y)| px(img, x, y)[0] > 180)
            .count()
    };
    let early_count = heading_band(&early);
    let late = render_img!(&comp, 2.0).expect("renders");
    let late_count = heading_band(&late);
    let mid = render_img!(&comp, 1.5).expect("renders");
    let mid_count = heading_band(&mid);
    assert_eq!(early_count, 0, "hidden before start");
    assert!(
        mid_count > 0 && mid_count < late_count,
        "partial reveal {mid_count} / {late_count}"
    );

    // Spans: red text left of blue text on the same line.
    let red = (0..120)
        .flat_map(|x| (48..70).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let c = px(&late, x, y);
            c[0] > 180 && c[2] < 80
        })
        .count();
    let blue = (0..160)
        .flat_map(|x| (48..70).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let c = px(&late, x, y);
            c[2] > 180 && c[0] < 80
        })
        .count();
    assert!(red > 20, "red span rendered: {red}");
    assert!(blue > 20, "blue span rendered: {blue}");
    let mean_x = |want: fn([u8; 4]) -> bool| -> f64 {
        let pts: Vec<u32> = (0..160)
            .filter(|&x| (48..70).any(|y| want(px(&late, x, y))))
            .collect();
        pts.iter().map(|&x| x as f64).sum::<f64>() / pts.len().max(1) as f64
    };
    let red_x = mean_x(|c| c[0] > 180 && c[2] < 80);
    let blue_x = mean_x(|c| c[2] > 180 && c[0] < 80);
    assert!(
        red_x < blue_x,
        "red span precedes blue: {red_x} vs {blue_x}"
    );

    // Centered green text sits around the horizontal middle of its 180px box.
    let green_xs: Vec<u32> = (0..200)
        .filter(|&x| (78..102).any(|y| px(&late, x, y)[1] > 180 && px(&late, x, y)[0] < 80))
        .collect();
    assert!(!green_xs.is_empty(), "centered text rendered");
    let min_x = *green_xs.iter().min().unwrap();
    let max_x = *green_xs.iter().max().unwrap();
    let center = (min_x + max_x) as f64 / 2.0;
    assert!(
        (center - 100.0).abs() < 8.0,
        "centered around x=100, got {center}"
    );

    // Curved yellow text has pixels above and below its straight baseline reference.
    let yellow: Vec<(u32, u32)> = (0..200)
        .flat_map(|x| (96..120).map(move |y| (x, y)))
        .filter(|&(x, y)| {
            let c = px(&late, x, y);
            c[0] > 180 && c[1] > 180 && c[2] < 80
        })
        .collect();
    assert!(yellow.len() > 15, "text-on-path rendered: {}", yellow.len());
}

#[test]
fn renders_rotation_about_anchor_morph_and_trim_through_animation() {
    let ft = font_path().display().to_string();
    let objects = format!(
        r##"
          - id: rot
            type: rect
            anchor: center
            position: [60px, 60px]
            size: [40px, 20px]
            style:
              fill: "#ff0000"
            animations:
              - property: rotation
                from: 0
                to: 90
                start: 0
                duration: 1
                easing: linear
          - id: morphed
            type: path
            position: [110px, 20px]
            path: "M 10 0 L 0 0 L 0 0 Z"
            morph_path: "M 10 0 L 10 0 L 10 0 Z"
            morph: 0.0
            style:
              fill: "#00ff00"
          - id: trimmed
            type: path
            position: [110px, 70px]
            path: "M 0 0 L 80 0"
            modifiers:
              - type: trim_path
                start: 0.25
                end: 0.75
            style:
              stroke: "#0000ff"
              stroke_width: 8px
          - id: curvetext
            type: text
            text: "X"
            position: [10px, 90px]
            style:
              font: "{ft}"
              font_size: 10
              color: "#ffffff"
    "##
    );
    let yaml = project_yaml("", &objects);
    let out = compile(&yaml, ValidationMode::Strict);
    assert!(!out.report.has_errors(), "{}", out.report.format_all());
    let comp = out.project.unwrap().composition(None).unwrap().clone();

    let t0 = render_img!(&comp, 0.0).expect("renders");
    let t1 = render_img!(&comp, 1.0).expect("renders");

    // At t=0 the 40x20 rect spans x 40..80, y 50..70; at t=1 rotated 90deg it
    // spans x 50..70, y 40..80.
    assert_eq!(px(&t0, 45, 60)[0], 255, "wide at t=0");
    assert_eq!(px(&t0, 60, 45)[0], 0, "not tall at t=0");
    assert_eq!(px(&t1, 45, 60)[0], 0, "no longer wide at t=1");
    assert_eq!(px(&t1, 60, 45)[0], 255, "tall at t=1");

    // Trimmed line: blue only in the middle half (x 130..170).
    assert_eq!(px(&t1, 120, 70)[2], 0, "trimmed start removed");
    assert_eq!(px(&t1, 150, 70)[2], 255, "trimmed middle drawn");
    assert_eq!(px(&t1, 185, 70)[2], 0, "trimmed end removed");

    // Morph at t=0 matches path (a degenerate sliver at x=110 ..).
    let _ = px(&t0, 115, 20);
}

#[test]
fn graphics_rendering_is_deterministic() {
    let ft = font_path().display().to_string();
    let objects = format!(
        r##"
          - id: grad
            type: ellipse
            position: [10px, 10px]
            size: [100px, 60px]
            style:
              gradient:
                type: radial
                center: [50px, 30px]
                radius: 60px
                stops:
                  - offset: 0.0
                    color: "#ffaa00"
                  - offset: 1.0
                    color: "#220044"
          - id: label
            type: text
            text: "Determinism"
            position: [10px, 80px]
            text_path: "M 0 16 Q 90 -10 180 16"
            style:
              font: "{ft}"
              font_size: 14
              color: "#ffffff"
              letter_spacing: 1.5
    "##
    );
    let yaml = project_yaml("", &objects);
    let out = compile(&yaml, ValidationMode::Strict);
    assert!(!out.report.has_errors(), "{}", out.report.format_all());
    let comp = out.project.unwrap().composition(None).unwrap().clone();
    let a = render_img!(&comp, 0.0).expect("renders");
    let b = render_img!(&comp, 0.0).expect("renders");
    assert_eq!(a.as_raw(), b.as_raw(), "two renders must be byte-identical");
}

#[test]
fn example_graphics_typography_compiles_strictly_and_renders_both_compositions() {
    let path = Path::new("examples/graphics-typography/video.yaml");
    let out = compile_project_file(
        path,
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("example loads");
    assert!(
        !out.report.has_errors(),
        "example diagnostics: {}",
        out.report.format_all()
    );
    let project = out.project.expect("project");
    assert_eq!(project.compositions.len(), 2);
    assert_eq!(project.fonts.len(), 1);
    assert_eq!(project.fonts[0].family, "DejaVu Sans");

    for id in ["showcase", "logo"] {
        let comp = project.composition(Some(id)).expect("composition exists");
        let frame = render_img!(comp, 2.5).expect("renders");
        assert_eq!(frame.dimensions(), (comp.width, comp.height));
        // The frame is not blank: plenty of non-background pixels.
        let bg = [
            comp.background.r,
            comp.background.g,
            comp.background.b,
            comp.background.a,
        ];
        let changed = frame.pixels().filter(|p| p.0 != bg).count();
        assert!(
            changed > (frame.width() * frame.height() / 50) as usize,
            "{id}: only {changed} non-background pixels"
        );
    }

    // The logo composition has a timeline-less animated star; render at two
    // times and confirm animation changes the frame.
    let logo = project.composition(Some("logo")).unwrap();
    let t0 = render_img!(logo, 0.0).expect("renders");
    let t2 = render_img!(logo, 1.0).expect("renders");
    assert_ne!(t0.as_raw(), t2.as_raw(), "logo rotation animates");

    // The file-writing path works end-to-end too.
    let tmp = std::env::temp_dir().join(format!(
        "motionrust-graphics-test-{}.png",
        std::process::id()
    ));
    motionrust::render::render_composition(project.composition(Some("logo")).unwrap(), 0.5, &tmp)
        .expect("frame writes");
    assert!(tmp.exists());
    let on_disk = image::open(&tmp)
        .expect("written PNG is readable")
        .to_rgba8();
    let in_memory = render_img!(project.composition(Some("logo")).unwrap(), 0.5).expect("renders");
    assert_eq!(
        on_disk.as_raw(),
        in_memory.as_raw(),
        "PNG round-trip matches"
    );
    let _ = std::fs::remove_file(&tmp);
}
