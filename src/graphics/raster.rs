//! Deterministic software rasterizer: scanline-supersampled fills and
//! strokes with gradients/patterns sampled per sub-sample, path clipping,
//! and textured quads. All blending is source-over with straight alpha.

use image::{Rgba, RgbaImage};

use super::paint::{FillRule, LineCap, LineJoin, StrokePaint};
use super::path::SubPath;

/// Number of sub-samples per axis (2x2 = 4 samples/pixel).
const SSAA: i32 = 1;

/// 2D affine transform: `x' = a*x + c*y + e`, `y' = b*x + d*y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn translate(tx: f64, ty: f64) -> Self {
        Self {
            e: tx,
            f: ty,
            ..Self::identity()
        }
    }

    pub fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            d: sy,
            ..Self::identity()
        }
    }

    pub fn rotate_deg(deg: f64) -> Self {
        let r = deg.to_radians();
        let (sin_r, cos_r) = r.sin_cos();
        Self {
            a: cos_r,
            b: sin_r,
            c: -sin_r,
            d: cos_r,
            e: 0.0,
            f: 0.0,
        }
    }

    /// Composition: `self ∘ other` (apply `other` first, then `self`).
    pub fn compose(&self, other: &Affine) -> Affine {
        Affine {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    pub fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    pub fn invert(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() <= f64::EPSILON {
            return None;
        }
        let inv = 1.0 / det;
        let a = self.d * inv;
        let b = -self.b * inv;
        let c = -self.c * inv;
        let d = self.a * inv;
        let e = -(a * self.e + c * self.f);
        let f = -(b * self.e + d * self.f);
        Some(Affine { a, b, c, d, e, f })
    }

    /// Object transform: maps local coordinates (object box, anchor at
    /// `anchor`) to world coordinates with the anchor point landing on
    /// `position`, extended by `scale` and `rotation_deg`.
    pub fn from_object(
        position: [f64; 2],
        anchor: [f64; 2],
        scale: [f64; 2],
        rotation_deg: f64,
    ) -> Affine {
        let t = Affine::translate(position[0], position[1]);
        let r = Affine::rotate_deg(rotation_deg);
        let s = Affine::scale(scale[0], scale[1]);
        let back = Affine::translate(-anchor[0], -anchor[1]);
        t.compose(&r).compose(&s).compose(&back)
    }

    pub fn transform_subpaths(&self, subs: &[SubPath]) -> Vec<SubPath> {
        subs.iter()
            .map(|s| SubPath {
                points: s.points.iter().map(|p| self.apply(*p)).collect(),
                closed: s.closed,
            })
            .collect()
    }
}

pub fn subpaths_bounds(subs: &[SubPath]) -> Option<([f64; 2], [f64; 2])> {
    let mut min: Option<[f64; 2]> = None;
    let mut max: Option<[f64; 2]> = None;
    for s in subs {
        if let Some((lo, hi)) = s.bounds() {
            min = Some(match min {
                None => lo,
                Some(m) => [m[0].min(lo[0]), m[1].min(lo[1])],
            });
            max = Some(match max {
                None => hi,
                Some(m) => [m[0].max(hi[0]), m[1].max(hi[1])],
            });
        }
    }
    match (min, max) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    }
}

/// Winding number (nonzero rule) / crossing parity (even-odd rule) test.
pub fn point_inside(p: [f64; 2], subs: &[SubPath], rule: FillRule) -> bool {
    let mut winding: i32 = 0;
    let mut crossings: i32 = 0;
    for sub in subs {
        let n = sub.points.len();
        if n < 2 {
            continue;
        }
        let seg_count = if sub.closed { n } else { n - 1 };
        for i in 0..seg_count {
            let a = sub.points[i];
            let b = sub.points[(i + 1) % n];
            if a[1] <= p[1] {
                if b[1] > p[1] {
                    // Downward (increasing-y) crossing: edge crosses the
                    // horizontal ray to the right of p iff cross > 0.
                    let cross = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
                    if cross > 0.0 {
                        winding += 1;
                        crossings += 1;
                    }
                }
            } else if b[1] <= p[1] {
                // Upward (decreasing-y) crossing: ray crosses to the right
                // of p iff cross < 0.
                let cross = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
                if cross < 0.0 {
                    winding -= 1;
                    crossings += 1;
                }
            }
        }
    }
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => crossings % 2 != 0,
    }
}

fn blend_source_over(canvas: &mut RgbaImage, x: u32, y: u32, src_premult: [f64; 3], src_a: f64) {
    if src_a <= 0.0 {
        return;
    }
    let dst = canvas.get_pixel(x, y).0;
    let da = dst[3] as f64 / 255.0;
    let out_a = src_a + da * (1.0 - src_a);
    if out_a <= f64::EPSILON {
        canvas.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        return;
    }
    let inv = 1.0 - src_a;
    let mut out = [0u8; 4];
    for i in 0..3 {
        let dc = dst[i] as f64 / 255.0;
        let oc = (src_premult[i] + dc * da * inv) / out_a;
        out[i] = (oc.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    out[3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
    canvas.put_pixel(x, y, Rgba(out));
}

/// Fill `subs` (world space) sampling `paint` per sub-sample. `paint`
/// receives world-space points (the caller converts to local space when
/// needed). `clip`, when present, restricts coverage to inside the clip
/// subpaths (start point must be inside for every sub-sample).
pub fn fill_subpaths(
    canvas: &mut RgbaImage,
    subs: &[SubPath],
    rule: FillRule,
    paint: &dyn Fn([f64; 2]) -> [f64; 4],
    opacity: f64,
    clip: Option<(&[SubPath], FillRule)>,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 || subs.is_empty() {
        return;
    }
    let Some((min, max)) = subpaths_bounds(subs) else {
        return;
    };
    let width = canvas.width() as i32;
    let height = canvas.height() as i32;
    let x0 = (min[0].floor() as i32).max(0);
    let y0 = (min[1].floor() as i32).max(0);
    let x1 = ((max[0].ceil() as i32 - 1).min(width - 1)).max(x0 - 1);
    let y1 = ((max[1].ceil() as i32 - 1).min(height - 1)).max(y0 - 1);
    if x1 < x0 || y1 < y0 {
        return;
    }
    // Include clip bounds intersection to bound work when clip is smaller.
    let (mut bx0, mut by0, mut bx1, mut by1) = (x0, y0, x1, y1);
    if let Some((clip_subs, _)) = clip {
        if let Some((cmin, cmax)) = subpaths_bounds(clip_subs) {
            bx0 = bx0.max(cmin[0].floor() as i32);
            by0 = by0.max(cmin[1].floor() as i32);
            bx1 = bx1.min(cmax[0].ceil() as i32 - 1);
            by1 = by1.min(cmax[1].ceil() as i32 - 1);
        }
    }
    if bx1 < bx0 || by1 < by0 {
        return;
    }

    // Scanline fill. For each sub-scanline we collect the x positions where
    // edges cross, sort them once, and derive inside spans from the winding
    // number. Inside spans are then blended with analytic horizontal
    // coverage (and SSAA vertically). This is O(rows * edges +
    // covered_pixels) rather than O(pixels * edges), which is what made the
    // per-pixel `point_inside` scan the render bottleneck.
    let inv_ssaa = 1.0 / SSAA as f64;
    let row_len = (bx1 - bx0 + 1) as usize;
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    let mut spans: Vec<(f64, f64)> = Vec::new();
    let mut row_premult = vec![0.0f64; row_len * 3];
    let mut row_coverage = vec![0.0f64; row_len];

    for py in by0..=by1 {
        row_premult.fill(0.0);
        row_coverage.fill(0.0);

        for sy in 0..SSAA {
            let sample_y = py as f64 + (sy as f64 + 0.5) * inv_ssaa;

            crossings.clear();
            collect_crossings(subs, sample_y, &mut crossings);
            if crossings.len() < 2 {
                continue;
            }
            crossings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

            // Derive inside spans from the winding number as we sweep x.
            spans.clear();
            let mut winding = 0i32;
            let mut span_start = 0.0f64;
            for &(x, dir) in crossings.iter() {
                let was_inside = winding != 0;
                winding += dir;
                let is_inside = winding != 0;
                if !was_inside && is_inside {
                    span_start = x;
                } else if was_inside && !is_inside {
                    spans.push((span_start, x));
                }
            }

            // EvenOdd uses crossing parity instead of the winding number.
            if rule == FillRule::EvenOdd {
                spans.clear();
                let mut i = 0;
                while i + 1 < crossings.len() {
                    spans.push((crossings[i].0, crossings[i + 1].0));
                    i += 2;
                }
            }

            let sample_weight = inv_ssaa; // one of SSAA vertical sub-samples
            for (sx0, sx1) in spans.iter().copied() {
                if sx1 <= sx0 {
                    continue;
                }
                let start = ((sx0 - bx0 as f64).floor().max(0.0)) as usize;
                let end = ((sx1 - bx0 as f64).ceil() as isize).clamp(0, row_len as isize) as usize;
                for xi in start..end {
                    let px = bx0 + xi as i32;
                    // Horizontal coverage of this pixel by [sx0, sx1].
                    let lo = sx0.max(px as f64);
                    let hi = sx1.min(px as f64 + 1.0);
                    let cov = (hi - lo).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        continue;
                    }
                    let p = [px as f64 + 0.5, sample_y];
                    if let Some((clip_subs, clip_rule)) = clip {
                        if !point_inside(p, clip_subs, clip_rule) {
                            continue;
                        }
                    }
                    let c = paint(p);
                    let a = c[3] * cov * sample_weight;
                    row_coverage[xi] += a;
                    row_premult[xi * 3] += c[0] * a;
                    row_premult[xi * 3 + 1] += c[1] * a;
                    row_premult[xi * 3 + 2] += c[2] * a;
                }
            }
        }

        // Blend this pixel row into the canvas.
        for xi in 0..row_len {
            let a = row_coverage[xi] * opacity;
            if a <= 0.0 {
                continue;
            }
            let px = (bx0 + xi as i32) as u32;
            blend_source_over(
                canvas,
                px,
                py as u32,
                [
                    row_premult[xi * 3] * opacity,
                    row_premult[xi * 3 + 1] * opacity,
                    row_premult[xi * 3 + 2] * opacity,
                ],
                a,
            );
        }
    }
}

/// Collect signed edge crossings at horizontal line `y` as `(x, direction)`,
/// where direction is +1 for a downward (increasing-y) edge and -1 for an
/// upward edge. This is the standard even-odd/non-zero scanline primitive.
fn collect_crossings(subs: &[SubPath], y: f64, out: &mut Vec<(f64, i32)>) {
    for sub in subs {
        let n = sub.points.len();
        if n < 2 {
            continue;
        }
        let seg_count = if sub.closed { n } else { n - 1 };
        for i in 0..seg_count {
            let a = sub.points[i];
            let b = sub.points[(i + 1) % n];
            if a[1] == b[1] {
                continue; // horizontal edges never cross a scanline
            }
            let (dir, (lo, hi)) = if a[1] < b[1] {
                (1, (a, b))
            } else {
                (-1, (b, a))
            };
            if y < lo[1] || y >= hi[1] {
                continue;
            }
            let t = (y - lo[1]) / (hi[1] - lo[1]);
            let x = lo[0] + (hi[0] - lo[0]) * t;
            out.push((x, dir));
        }
    }
}

/// Apply dash pattern to a polyline, yielding the visible ("on") pieces.
/// `closed` wraps the dash pattern around the loop.
fn dash_pieces(
    points: &[[f64; 2]],
    closed: bool,
    dash: &[f64],
    dash_offset: f64,
) -> Vec<Vec<[f64; 2]>> {
    if dash.is_empty() || dash.iter().all(|d| *d <= 0.0) {
        let mut pts = points.to_vec();
        if closed && pts.len() > 1 {
            pts.push(pts[0]);
        }
        return vec![pts];
    }
    let mut pattern: Vec<f64> = dash.iter().map(|d| d.max(0.0)).collect();
    if pattern.len() % 2 == 1 {
        let doubled = pattern.clone();
        pattern.extend(doubled);
    }
    let total_pattern: f64 = pattern.iter().sum();
    if total_pattern <= f64::EPSILON {
        return Vec::new();
    }
    // Starting phase: dash_offset shifts the pattern backwards (SVG semantics:
    // positive offset moves the pattern start forward along the path).
    let mut phase = dash_offset.rem_euclid(total_pattern);
    let mut dash_index = 0usize;
    let mut phase_left = pattern[0];
    while phase >= phase_left && phase > f64::EPSILON {
        phase -= phase_left;
        dash_index = (dash_index + 1) % pattern.len();
        phase_left = pattern[dash_index];
    }
    phase_left -= phase;

    let mut extended: Vec<[f64; 2]> = points.to_vec();
    if closed && extended.len() > 1 {
        extended.push(extended[0]);
    }
    if extended.len() < 2 {
        return Vec::new();
    }
    let is_on = |idx: usize| idx.is_multiple_of(2);
    let mut pieces: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut current: Vec<[f64; 2]> = Vec::new();
    let mut current_on = is_on(dash_index);
    if current_on {
        current.push(extended[0]);
    }
    for w in extended.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg_len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if seg_len <= f64::EPSILON {
            continue;
        }
        let mut traveled = 0.0;
        while traveled < seg_len - f64::EPSILON {
            let step = phase_left.min(seg_len - traveled);
            let t1 = (traveled + step) / seg_len;
            let p_end = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
            if is_on(dash_index) {
                if current.is_empty() {
                    let t0 = traveled / seg_len;
                    current.push([a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0]);
                }
                if current.last().map(|p| *p != p_end).unwrap_or(false) {
                    current.push(p_end);
                }
            }
            traveled += step;
            phase_left -= step;
            if phase_left <= f64::EPSILON {
                dash_index = (dash_index + 1) % pattern.len();
                phase_left = pattern[dash_index];
                let now_on = is_on(dash_index);
                if current_on && !now_on {
                    if current.len() >= 2 {
                        pieces.push(std::mem::take(&mut current));
                    } else {
                        current.clear();
                    }
                } else if !current_on && now_on {
                    current.push(p_end);
                }
                current_on = now_on;
            }
        }
        if is_on(dash_index) && current.last().map(|p| *p != b).unwrap_or(false) {
            current.push(b);
        }
    }
    // For closed paths a piece may wrap the seam; merging first/last pieces
    // is an approximation correction when both touch the start point.
    if current_on && current.len() >= 2 {
        pieces.push(current);
    }
    if closed && pieces.len() > 1 {
        let first_pt = extended[0];
        let touches = |piece: &[Vec<[f64; 2]>], idx: usize, at_start: bool| -> bool {
            let p = if at_start {
                piece[idx].first().copied()
            } else {
                piece[idx].last().copied()
            };
            p.map(|q| (q[0] - first_pt[0]).abs() < 1e-9 && (q[1] - first_pt[1]).abs() < 1e-9)
                .unwrap_or(false)
        };
        if touches(&pieces, 0, true) && touches(&pieces, pieces.len() - 1, false) {
            let last = pieces.pop().unwrap();
            let mut merged = last;
            merged.extend(pieces[0].iter().copied());
            pieces[0] = merged;
        }
    }
    pieces
}

fn offset_point(p: [f64; 2], normal: [f64; 2], half: f64) -> [f64; 2] {
    [p[0] + normal[0] * half, p[1] + normal[1] * half]
}

fn line_intersection(p1: [f64; 2], d1: [f64; 2], p2: [f64; 2], d2: [f64; 2]) -> Option<[f64; 2]> {
    let det = d1[0] * d2[1] - d1[1] * d2[0];
    if det.abs() <= f64::EPSILON {
        return None;
    }
    let t = ((p2[0] - p1[0]) * d2[1] - (p2[1] - p1[1]) * d2[0]) / det;
    Some([p1[0] + d1[0] * t, p1[1] + d1[1] * t])
}

/// Build the filled outline polygon for stroking one polyline piece.
fn stroke_outline(piece: &[[f64; 2]], closed_loop: bool, style: &StrokePaint) -> Option<SubPath> {
    let half = style.width / 2.0;
    if half <= f64::EPSILON || piece.len() < 2 {
        return None;
    }
    let dirs: Vec<[f64; 2]> = piece
        .windows(2)
        .map(|w| normalize([w[1][0] - w[0][0], w[1][1] - w[0][1]]))
        .collect();
    if dirs.is_empty() {
        return None;
    }
    let normal = |d: [f64; 2]| [-d[1], d[0]];

    // Per-vertex left offsets (with join handling baked in as point runs).
    let mut left: Vec<[f64; 2]> = Vec::new();
    let mut right: Vec<[f64; 2]> = Vec::new();
    let n = piece.len();
    for vi in 0..n {
        let prev_dir = if vi == 0 {
            if closed_loop {
                dirs[n - 2]
            } else {
                dirs[0]
            }
        } else {
            dirs[vi - 1]
        };
        let next_dir = if vi == n - 1 {
            if closed_loop {
                dirs[0]
            } else {
                dirs[n - 2]
            }
        } else {
            dirs[vi]
        };
        let p = piece[vi];
        let is_endpoint = !closed_loop && (vi == 0 || vi == n - 1);
        if is_endpoint {
            let d = if vi == 0 { dirs[0] } else { dirs[n - 2] };
            let nm = normal(d);
            left.push(offset_point(p, nm, half));
            right.push(offset_point(p, [-nm[0], -nm[1]], half));
            continue;
        }
        let turn_same_dir =
            (prev_dir[0] - next_dir[0]).abs() < 1e-12 && (prev_dir[1] - next_dir[1]).abs() < 1e-12;
        if turn_same_dir {
            let nm = normal(prev_dir);
            left.push(offset_point(p, nm, half));
            right.push(offset_point(p, [-nm[0], -nm[1]], half));
            continue;
        }
        let n_prev = normal(prev_dir);
        let n_next = normal(next_dir);
        match style.join {
            LineJoin::Bevel => {
                left.push(offset_point(p, n_prev, half));
                left.push(offset_point(p, n_next, half));
                right.push(offset_point(p, [-n_prev[0], -n_prev[1]], half));
                right.push(offset_point(p, [-n_next[0], -n_next[1]], half));
            }
            LineJoin::Round => {
                let add_arc = |out: &mut Vec<[f64; 2]>, from: [f64; 2], to: [f64; 2]| {
                    let a0 = from[1].atan2(from[0]);
                    let mut a1 = to[1].atan2(to[0]);
                    // Short arc between the two normals.
                    while a1 - a0 > std::f64::consts::PI {
                        a1 -= std::f64::consts::TAU;
                    }
                    while a1 - a0 < -std::f64::consts::PI {
                        a1 += std::f64::consts::TAU;
                    }
                    let sweep = (a1 - a0).abs();
                    let steps = ((sweep / (std::f64::consts::PI / 8.0)).ceil() as usize).max(1);
                    for i in 0..=steps {
                        let a = a0 + (a1 - a0) * i as f64 / steps as f64;
                        out.push([p[0] + a.cos() * half, p[1] + a.sin() * half]);
                    }
                };
                add_arc(&mut left, n_prev, n_next);
                add_arc(
                    &mut right,
                    [-n_prev[0], -n_prev[1]],
                    [-n_next[0], -n_next[1]],
                );
            }
            LineJoin::Miter => {
                let miter_for = |side: f64| -> Option<[f64; 2]> {
                    let lp_prev = offset_point(p, [n_prev[0] * side, n_prev[1] * side], half);
                    let lp_next = offset_point(p, [n_next[0] * side, n_next[1] * side], half);
                    let m = line_intersection(lp_prev, prev_dir, lp_next, next_dir)?;
                    let miter_len = ((m[0] - p[0]).powi(2) + (m[1] - p[1]).powi(2)).sqrt();
                    if miter_len <= style.miter_limit.max(1.0) * half {
                        Some(m)
                    } else {
                        None
                    }
                };
                match (miter_for(1.0), miter_for(-1.0)) {
                    (Some(ml), Some(mr)) => {
                        left.push(ml);
                        right.push(mr);
                    }
                    _ => {
                        left.push(offset_point(p, n_prev, half));
                        left.push(offset_point(p, n_next, half));
                        right.push(offset_point(p, [-n_prev[0], -n_prev[1]], half));
                        right.push(offset_point(p, [-n_next[0], -n_next[1]], half));
                    }
                }
            }
        }
    }

    let mut outline: Vec<[f64; 2]> = Vec::new();
    // Cap handling at the start (non-loop pieces only).
    if !closed_loop {
        let d0 = dirs[0];
        let nm = normal(d0);
        let start = piece[0];
        match style.cap {
            LineCap::Butt => {}
            LineCap::Square => {
                let ext = [start[0] - d0[0] * half, start[1] - d0[1] * half];
                let l = offset_point(ext, nm, half);
                let r = offset_point(ext, [-nm[0], -nm[1]], half);
                outline.push(l);
                outline.push(r);
            }
            LineCap::Round => {
                let a0 = nm[1].atan2(nm[0]);
                for i in 0..=4 {
                    // Semicircle from left normal around the back to right normal.
                    let a = a0 + std::f64::consts::PI * i as f64 / 4.0;
                    outline.push([start[0] + a.cos() * half, start[1] + a.sin() * half]);
                }
            }
        }
    }
    outline.extend(left.iter().copied());
    if !closed_loop {
        let dn = dirs[n - 2];
        let nm = normal(dn);
        let end = piece[n - 1];
        match style.cap {
            LineCap::Butt => {}
            LineCap::Square => {
                let ext = [end[0] + dn[0] * half, end[1] + dn[1] * half];
                outline.push(offset_point(ext, nm, half));
                outline.push(offset_point(ext, [-nm[0], -nm[1]], half));
            }
            LineCap::Round => {
                // Sweep from the right normal, around the forward tip, to the left normal.
                let a0 = (-nm[1]).atan2(-nm[0]);
                for i in 0..=4 {
                    let a = a0 + std::f64::consts::PI * i as f64 / 4.0;
                    outline.push([end[0] + a.cos() * half, end[1] + a.sin() * half]);
                }
            }
        }
    }
    outline.extend(right.iter().rev().copied());
    if outline.len() < 3 {
        return None;
    }
    Some(SubPath::new(outline, true))
}

fn normalize(v: [f64; 2]) -> [f64; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len <= f64::EPSILON {
        [1.0, 0.0]
    } else {
        [v[0] / len, v[1] / len]
    }
}

/// Stroke `subs` (world space) with `style`, sampling `style.paint`
/// through the `paint` closure at world points.
pub fn stroke_subpaths(
    canvas: &mut RgbaImage,
    subs: &[SubPath],
    style: &StrokePaint,
    paint: &dyn Fn([f64; 2]) -> [f64; 4],
    opacity: f64,
    clip: Option<(&[SubPath], FillRule)>,
) {
    if style.width <= 0.0 || opacity <= 0.0 {
        return;
    }
    for sub in subs {
        if sub.points.len() < 2 {
            continue;
        }
        let pieces = dash_pieces(&sub.points, sub.closed, &style.dash, style.dash_offset);
        for piece in &pieces {
            if piece.len() < 2 {
                continue;
            }
            // A closed piece produced by dash_pieces repeats the first point
            // at the end; drop the duplicate for loop outline building.
            let (pts, is_loop) = if sub.closed && piece.len() > 2 {
                let mut v = piece.clone();
                if (v[0][0] - v[v.len() - 1][0]).abs() < 1e-9
                    && (v[0][1] - v[v.len() - 1][1]).abs() < 1e-9
                {
                    v.pop();
                }
                let looped = v.len() >= 2 && style.dash.is_empty();
                (v, looped)
            } else {
                (piece.clone(), false)
            };
            if let Some(outline) = stroke_outline(&pts, is_loop, style) {
                let outlines = vec![outline];
                fill_subpaths(canvas, &outlines, FillRule::NonZero, paint, opacity, clip);
            }
        }
    }
}

/// Draw an image through an affine transform mapping source pixel
/// coordinates to world coordinates, with 2x2 supersampling and bilinear
/// filtering. `opacity` scales source alpha.
pub fn draw_textured_quad(
    canvas: &mut RgbaImage,
    image: &RgbaImage,
    transform: &Affine,
    opacity: f64,
    clip: Option<(&[SubPath], FillRule)>,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    let Some(inv) = transform.invert() else {
        return;
    };
    let iw = image.width() as f64;
    let ih = image.height() as f64;
    if iw <= 0.0 || ih <= 0.0 {
        return;
    }
    let corners = [
        transform.apply([0.0, 0.0]),
        transform.apply([iw, 0.0]),
        transform.apply([iw, ih]),
        transform.apply([0.0, ih]),
    ];
    let min = [
        corners.iter().map(|c| c[0]).fold(f64::INFINITY, f64::min),
        corners.iter().map(|c| c[1]).fold(f64::INFINITY, f64::min),
    ];
    let max = [
        corners
            .iter()
            .map(|c| c[0])
            .fold(f64::NEG_INFINITY, f64::max),
        corners
            .iter()
            .map(|c| c[1])
            .fold(f64::NEG_INFINITY, f64::max),
    ];
    let width = canvas.width() as i32;
    let height = canvas.height() as i32;
    let x0 = (min[0].floor() as i32).max(0);
    let y0 = (min[1].floor() as i32).max(0);
    let x1 = ((max[0].ceil() as i32 - 1).min(width - 1)).max(x0 - 1);
    let y1 = ((max[1].ceil() as i32 - 1).min(height - 1)).max(y0 - 1);
    if x1 < x0 || y1 < y0 {
        return;
    }
    let sample_bilinear = |sx: f64, sy: f64| -> [f64; 4] {
        let cx = (sx - 0.5).clamp(0.0, iw.max(1.0) - 1.0);
        let cy = (sy - 0.5).clamp(0.0, ih.max(1.0) - 1.0);
        let x_lo = cx.floor() as i32;
        let y_lo = cy.floor() as i32;
        let x_hi = (x_lo + 1).min(image.width() as i32 - 1).max(0);
        let y_hi = (y_lo + 1).min(image.height() as i32 - 1).max(0);
        let x_lo = x_lo.clamp(0, image.width() as i32 - 1);
        let y_lo = y_lo.clamp(0, image.height() as i32 - 1);
        let fx = cx - x_lo as f64;
        let fy = cy - y_lo as f64;
        let get = |x: i32, y: i32| {
            let px = image.get_pixel(x as u32, y as u32).0;
            [
                px[0] as f64 / 255.0,
                px[1] as f64 / 255.0,
                px[2] as f64 / 255.0,
                px[3] as f64 / 255.0,
            ]
        };
        let c00 = get(x_lo, y_lo);
        let c10 = get(x_hi, y_lo);
        let c01 = get(x_lo, y_hi);
        let c11 = get(x_hi, y_hi);
        let mut out = [0.0; 4];
        for i in 0..4 {
            let top = c00[i] * (1.0 - fx) + c10[i] * fx;
            let bot = c01[i] * (1.0 - fx) + c11[i] * fx;
            out[i] = top * (1.0 - fy) + bot * fy;
        }
        out
    };
    for py in y0..=y1 {
        for px in x0..=x1 {
            let mut premult = [0.0f64; 3];
            let mut alpha = 0.0f64;
            let mut inside = 0;
            for sy in 0..2 {
                for sx in 0..2 {
                    let p = [
                        px as f64 + (sx as f64 + 0.5) / 2.0,
                        py as f64 + (sy as f64 + 0.5) / 2.0,
                    ];
                    if let Some((clip_subs, clip_rule)) = clip {
                        if !point_inside(p, clip_subs, clip_rule) {
                            continue;
                        }
                    }
                    let src = inv.apply(p);
                    if src[0] < 0.0 || src[0] > iw || src[1] < 0.0 || src[1] > ih {
                        continue;
                    }
                    inside += 1;
                    let c = sample_bilinear(src[0], src[1]);
                    premult[0] += c[0] * c[3] / 4.0;
                    premult[1] += c[1] * c[3] / 4.0;
                    premult[2] += c[2] * c[3] / 4.0;
                    alpha += c[3] / 4.0;
                }
            }
            if inside > 0 && alpha > 0.0 {
                blend_source_over(
                    canvas,
                    px as u32,
                    py as u32,
                    [
                        premult[0] * opacity,
                        premult[1] * opacity,
                        premult[2] * opacity,
                    ],
                    alpha * opacity,
                );
            }
        }
    }
}

/// Per-vertex UV coordinates for a textured triangle. UVs are in source
/// pixel space (0..width, 0..height).
pub type TriangleUvs = [[f64; 2]; 3];

/// Draw one landmark triangle with a bilinearly filtered texture, using a
/// 2x2 supersampled coverage test. Vertices are in world space; `uvs` are the
/// matching source-image coordinates. This is the primitive that lets rigged
/// meshes render *art* (a face texture) instead of wireframe.
pub fn draw_textured_triangle(
    canvas: &mut RgbaImage,
    image: &RgbaImage,
    vertices: [[f64; 2]; 3],
    uvs: TriangleUvs,
    opacity: f64,
    clip: Option<(&[SubPath], FillRule)>,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return;
    }
    if image.width() == 0 || image.height() == 0 {
        return;
    }
    let [p0, p1, p2] = vertices;
    let area = edge(p0, p1, p2);
    if area.abs() <= 1e-12 {
        return;
    }
    let min_x = p0[0].min(p1[0]).min(p2[0]);
    let max_x = p0[0].max(p1[0]).max(p2[0]);
    let min_y = p0[1].min(p1[1]).min(p2[1]);
    let max_y = p0[1].max(p1[1]).max(p2[1]);
    let width = canvas.width() as i32;
    let height = canvas.height() as i32;
    let x0 = (min_x.floor() as i32).max(0);
    let y0 = (min_y.floor() as i32).max(0);
    let x1 = (max_x.ceil() as i32).min(width);
    let y1 = (max_y.ceil() as i32).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let inv_ssaa = 1.0 / SSAA as f64;
    let samples = (SSAA * SSAA) as f64;
    let iw = image.width() as f64;
    let ih = image.height() as f64;
    for py in y0..y1 {
        for px in x0..x1 {
            let mut accum = [0.0f64; 4];
            let mut covered = 0.0f64;
            for sy in 0..SSAA {
                for sx in 0..SSAA {
                    let p = [
                        px as f64 + (sx as f64 + 0.5) * inv_ssaa,
                        py as f64 + (sy as f64 + 0.5) * inv_ssaa,
                    ];
                    let (w0, w1, w2) = barycentric(p0, p1, p2, area, p);
                    if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                        continue;
                    }
                    if let Some((clip_subs, clip_rule)) = clip {
                        if !point_inside(p, clip_subs, clip_rule) {
                            continue;
                        }
                    }
                    let u = w0 * uvs[0][0] + w1 * uvs[1][0] + w2 * uvs[2][0];
                    let v = w0 * uvs[0][1] + w1 * uvs[1][1] + w2 * uvs[2][1];
                    let texel = sample_bilinear(image, u.clamp(0.0, iw), v.clamp(0.0, ih));
                    let ta = texel[3];
                    accum[0] += texel[0] * ta;
                    accum[1] += texel[1] * ta;
                    accum[2] += texel[2] * ta;
                    accum[3] += ta;
                    covered += 1.0;
                }
            }
            if covered <= 0.0 {
                continue;
            }
            let cov = covered / samples;
            let a = (accum[3] / covered) * cov * opacity;
            if a <= 0.0 {
                continue;
            }
            let inv = 1.0 / (accum[3] / covered).max(1e-9);
            blend_source_over(
                canvas,
                px as u32,
                py as u32,
                [
                    accum[0] / covered * inv * a,
                    accum[1] / covered * inv * a,
                    accum[2] / covered * inv * a,
                ],
                a,
            );
        }
    }
}

/// Draw a flat-shaded triangle with a solid color (used for solid-art meshes).
pub fn draw_solid_triangle(
    canvas: &mut RgbaImage,
    vertices: [[f64; 2]; 3],
    color: [f64; 4],
    opacity: f64,
    clip: Option<(&[SubPath], FillRule)>,
) {
    let path = SubPath::new(vec![vertices[0], vertices[1], vertices[2]], true);
    let paint = |_p: [f64; 2]| color;
    fill_subpaths(canvas, &[path], FillRule::NonZero, &paint, opacity, clip);
}

/// Edge function: positive when `p` is left of the directed edge a->b.
#[inline]
fn edge(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

/// Barycentric weights of `p` in triangle (p0,p1,p2) with signed `area`.
#[inline]
fn barycentric(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    area: f64,
    p: [f64; 2],
) -> (f64, f64, f64) {
    let w0 = edge(p1, p2, p) / area;
    let w1 = edge(p2, p0, p) / area;
    let w2 = 1.0 - w0 - w1;
    (w0, w1, w2)
}

/// Bilinear sample of `image` at source pixel coordinate `(x, y)`.
fn sample_bilinear(image: &RgbaImage, x: f64, y: f64) -> [f64; 4] {
    let iw = image.width() as i64;
    let ih = image.height() as i64;
    if iw <= 0 || ih <= 0 {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let cx = (x - 0.5).clamp(0.0, (iw - 1) as f64);
    let cy = (y - 0.5).clamp(0.0, (ih - 1) as f64);
    let x_lo = cx.floor() as i64;
    let y_lo = cy.floor() as i64;
    let x_hi = (x_lo + 1).min(iw - 1);
    let y_hi = (y_lo + 1).min(ih - 1);
    let fx = cx - x_lo as f64;
    let fy = cy - y_lo as f64;
    let at = |px: i64, py: i64| -> [f64; 4] {
        let p = image.get_pixel(px as u32, py as u32).0;
        [
            p[0] as f64 / 255.0,
            p[1] as f64 / 255.0,
            p[2] as f64 / 255.0,
            p[3] as f64 / 255.0,
        ]
    };
    let c00 = at(x_lo, y_lo);
    let c10 = at(x_hi, y_lo);
    let c01 = at(x_lo, y_hi);
    let c11 = at(x_hi, y_hi);
    let mut out = [0.0f64; 4];
    for i in 0..4 {
        let top = c00[i] * (1.0 - fx) + c10[i] * fx;
        let bottom = c01[i] * (1.0 - fx) + c11[i] * fx;
        out[i] = top * (1.0 - fy) + bottom * fy;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a regular polygon approximating a circle, in local coordinates.
    fn circle_subpath(cx: f64, cy: f64, r: f64, segments: usize) -> SubPath {
        let pts = (0..segments)
            .map(|i| {
                let t = std::f64::consts::TAU * (i as f64) / (segments as f64);
                [cx + r * t.cos(), cy + r * t.sin()]
            })
            .collect();
        SubPath::new(pts, true)
    }

    #[test]
    fn fills_a_circle_not_a_box() {
        let mut canvas = RgbaImage::from_pixel(120, 120, Rgba([0, 0, 0, 255]));
        let sub = circle_subpath(60.0, 60.0, 30.0, 96);
        let paint = |_p: [f64; 2]| [1.0, 1.0, 1.0, 1.0];
        fill_subpaths(&mut canvas, &[sub], FillRule::NonZero, &paint, 1.0, None);

        // Corners of the bounding box must stay black (a box fill would
        // light them up). Sample well inside the corners.
        for (x, y) in [(32u32, 32u32), (87, 32), (32, 87), (87, 87)] {
            let p = canvas.get_pixel(x, y).0;
            assert!(
                p[0] < 40,
                "corner ({x},{y}) should be empty for a circle, got {p:?}"
            );
        }

        // The center must be filled, and area should approximate pi*r^2.
        assert!(canvas.get_pixel(60, 60).0[0] > 200, "center must be filled");
        let white = canvas.pixels().filter(|p| p.0[0] > 200).count() as f64;
        let expected = std::f64::consts::PI * 30.0 * 30.0;
        assert!(
            (white - expected).abs() / expected < 0.08,
            "filled area {white} should be close to pi*r^2 {expected}"
        );
    }

    #[test]
    fn nonzero_hole_is_not_filled() {
        // Outer square with an inner square wound the opposite way: the
        // NonZero rule must leave the hole transparent.
        let mut canvas = RgbaImage::from_pixel(40, 40, Rgba([0, 0, 0, 255]));
        let outer = SubPath::new(
            vec![[5.0, 5.0], [35.0, 5.0], [35.0, 35.0], [5.0, 35.0]],
            true,
        );
        let inner = SubPath::new(
            vec![[15.0, 15.0], [15.0, 25.0], [25.0, 25.0], [25.0, 15.0]],
            true,
        );
        let paint = |_p: [f64; 2]| [1.0, 1.0, 1.0, 1.0];
        fill_subpaths(
            &mut canvas,
            &[outer, inner],
            FillRule::NonZero,
            &paint,
            1.0,
            None,
        );

        assert!(
            canvas.get_pixel(20, 20).0[0] < 20,
            "inner hole must be empty"
        );
        assert!(
            canvas.get_pixel(8, 20).0[0] > 200,
            "outer area must be filled"
        );
    }
}
