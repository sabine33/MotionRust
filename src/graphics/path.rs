//! Vector path representation, construction, SVG path-data parsing,
//! flattening, arc-length utilities, trimming, and morphing.
//!
//! A [`Path`] is a sequence of move/line/curve/close segments in a 2D
//! coordinate space (x right, y down, matching canvas pixels). Curves are
//! flattened deterministically into polylines ([`SubPath`]) for
//! rasterization and measurement.

/// A flattened subpath: an ordered polyline plus a closed flag.
#[derive(Debug, Clone, PartialEq)]
pub struct SubPath {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

impl SubPath {
    pub fn new(points: Vec<[f64; 2]>, closed: bool) -> Self {
        Self { points, closed }
    }

    /// Total polyline length, including the closing segment when closed.
    pub fn length(&self) -> f64 {
        if self.points.len() < 2 {
            return 0.0;
        }
        let mut total = 0.0;
        for w in self.points.windows(2) {
            total += dist(w[0], w[1]);
        }
        if self.closed && self.points.len() > 2 {
            total += dist(*self.points.last().unwrap(), self.points[0]);
        }
        total
    }

    pub fn bounds(&self) -> Option<([f64; 2], [f64; 2])> {
        if self.points.is_empty() {
            return None;
        }
        let mut min = self.points[0];
        let mut max = self.points[0];
        for p in &self.points {
            min[0] = min[0].min(p[0]);
            min[1] = min[1].min(p[1]);
            max[0] = max[0].max(p[0]);
            max[1] = max[1].max(p[1]);
        }
        Some((min, max))
    }

    /// Point at arc length `d` (clamped to `[0, length]`), plus the unit
    /// tangent direction there. For closed subpaths `d` wraps.
    pub fn point_at_length(&self, d: f64) -> Option<([f64; 2], [f64; 2])> {
        if self.points.is_empty() {
            return None;
        }
        if self.points.len() == 1 {
            return Some((self.points[0], [1.0, 0.0]));
        }
        let total = self.length();
        if total <= f64::EPSILON {
            return Some((self.points[0], [1.0, 0.0]));
        }
        let mut target = d.clamp(0.0, total);
        let n = self.points.len();
        let seg_count = if self.closed { n } else { n - 1 };
        for i in 0..seg_count {
            let a = self.points[i];
            let b = self.points[(i + 1) % n];
            let seg_len = dist(a, b);
            if seg_len <= f64::EPSILON {
                continue;
            }
            if target <= seg_len || i == seg_count - 1 {
                let t = if seg_len > f64::EPSILON {
                    (target / seg_len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let tangent = normalize([b[0] - a[0], b[1] - a[1]]);
                return Some((p, tangent));
            }
            target -= seg_len;
        }
        Some((self.points[n - 1], [1.0, 0.0]))
    }

    /// Resample to `count` points evenly by arc length (closed subpaths wrap
    /// and do not repeat the first point at the end).
    pub fn resample(&self, count: usize) -> Vec<[f64; 2]> {
        if count == 0 || self.points.is_empty() {
            return Vec::new();
        }
        if self.points.len() == 1 || count == 1 {
            return vec![self.points[0]; count];
        }
        let total = self.length();
        if total <= f64::EPSILON {
            return vec![self.points[0]; count];
        }
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let d = if self.closed {
                total * i as f64 / count as f64
            } else {
                total * i as f64 / (count - 1).max(1) as f64
            };
            if let Some((p, _)) = self.point_at_length(d) {
                out.push(p);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathSegment {
    MoveTo([f64; 2]),
    LineTo([f64; 2]),
    CubicTo {
        control1: [f64; 2],
        control2: [f64; 2],
        end: [f64; 2],
    },
    QuadTo {
        control: [f64; 2],
        end: [f64; 2],
    },
    Close,
}

/// An editable vector path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Path {
    pub segments: Vec<PathSegment>,
}

impl Path {
    pub fn new() -> Self {
        Self {
            segments: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn move_to(&mut self, p: [f64; 2]) {
        self.segments.push(PathSegment::MoveTo(p));
    }

    pub fn line_to(&mut self, p: [f64; 2]) {
        self.segments.push(PathSegment::LineTo(p));
    }

    pub fn cubic_to(&mut self, control1: [f64; 2], control2: [f64; 2], end: [f64; 2]) {
        self.segments.push(PathSegment::CubicTo {
            control1,
            control2,
            end,
        });
    }

    pub fn quad_to(&mut self, control: [f64; 2], end: [f64; 2]) {
        self.segments.push(PathSegment::QuadTo { control, end });
    }

    pub fn close(&mut self) {
        self.segments.push(PathSegment::Close);
    }

    /// Axis-aligned rectangle with an optional corner radius.
    pub fn rect(x: f64, y: f64, w: f64, h: f64, corner_radius: f64) -> Self {
        let mut p = Path::new();
        let r = corner_radius.clamp(0.0, (w.min(h) / 2.0).max(0.0));
        if r <= f64::EPSILON {
            p.move_to([x, y]);
            p.line_to([x + w, y]);
            p.line_to([x + w, y + h]);
            p.line_to([x, y + h]);
            p.close();
            return p;
        }
        p.move_to([x + r, y]);
        p.line_to([x + w - r, y]);
        p.cubic_to(
            [x + w - r + KAPPA * r, y],
            [x + w, y + r - KAPPA * r],
            [x + w, y + r],
        );
        p.line_to([x + w, y + h - r]);
        p.cubic_to(
            [x + w, y + h - r + KAPPA * r],
            [x + w - r + KAPPA * r, y + h],
            [x + w - r, y + h],
        );
        p.line_to([x + r, y + h]);
        p.cubic_to(
            [x + r - KAPPA * r, y + h],
            [x, y + h - r + KAPPA * r],
            [x, y + h - r],
        );
        p.line_to([x, y + r]);
        p.cubic_to([x, y + r - KAPPA * r], [x + r - KAPPA * r, y], [x + r, y]);
        p.close();
        p
    }

    /// Full ellipse (a circle when `rx == ry`), starting at the top.
    pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Self {
        let mut p = Path::new();
        append_arc(
            &mut p,
            [cx, cy],
            rx.max(0.0),
            ry.max(0.0),
            -std::f64::consts::FRAC_PI_2,
            std::f64::consts::TAU,
        );
        p.close();
        p
    }

    pub fn circle(cx: f64, cy: f64, r: f64) -> Self {
        Self::ellipse(cx, cy, r, r)
    }

    /// Regular polygon with `sides` vertices on a circle of `radius`,
    /// first vertex at the top (rotated by `rotation_deg`).
    pub fn regular_polygon(cx: f64, cy: f64, radius: f64, sides: u32, rotation_deg: f64) -> Self {
        let mut p = Path::new();
        if sides == 0 || radius <= 0.0 {
            return p;
        }
        for i in 0..sides {
            let a = rotation_deg.to_radians() - std::f64::consts::FRAC_PI_2
                + (std::f64::consts::TAU * i as f64 / sides as f64);
            let pt = [cx + radius * a.cos(), cy + radius * a.sin()];
            if i == 0 {
                p.move_to(pt);
            } else {
                p.line_to(pt);
            }
        }
        p.close();
        p
    }

    /// Star with alternating outer/inner vertices.
    pub fn star(
        cx: f64,
        cy: f64,
        outer_radius: f64,
        inner_radius: f64,
        points: u32,
        rotation_deg: f64,
    ) -> Self {
        let mut p = Path::new();
        if points == 0 || outer_radius <= 0.0 {
            return p;
        }
        let inner = inner_radius.clamp(0.0, outer_radius);
        let total = points * 2;
        for i in 0..total {
            let radius = if i % 2 == 0 { outer_radius } else { inner };
            let a = rotation_deg.to_radians() - std::f64::consts::FRAC_PI_2
                + (std::f64::consts::TAU * i as f64 / total as f64);
            let pt = [cx + radius * a.cos(), cy + radius * a.sin()];
            if i == 0 {
                p.move_to(pt);
            } else {
                p.line_to(pt);
            }
        }
        p.close();
        p
    }

    /// Straight polyline through `points`, optionally closed.
    pub fn polyline(points: &[[f64; 2]], closed: bool) -> Self {
        let mut p = Path::new();
        for (i, pt) in points.iter().enumerate() {
            if i == 0 {
                p.move_to(*pt);
            } else {
                p.line_to(*pt);
            }
        }
        if closed && points.len() > 1 {
            p.close();
        }
        p
    }

    /// Flatten all curves into polylines. `tolerance` is the maximum
    /// allowed distance (in px) between a curve and its polyline estimate.
    pub fn flatten(&self, tolerance: f64) -> Vec<SubPath> {
        let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
            tolerance
        } else {
            0.25
        };
        let mut out: Vec<SubPath> = Vec::new();
        let mut current: Vec<[f64; 2]> = Vec::new();
        let mut current_pt = [0.0, 0.0];
        let mut start_pt = [0.0, 0.0];
        let mut open = false;

        let finish =
            |out: &mut Vec<SubPath>, current: &mut Vec<[f64; 2]>, closed: bool, open: &mut bool| {
                if !current.is_empty() {
                    out.push(SubPath::new(std::mem::take(current), closed));
                }
                *open = false;
            };

        for seg in &self.segments {
            match *seg {
                PathSegment::MoveTo(p) => {
                    finish(&mut out, &mut current, false, &mut open);
                    current.push(p);
                    current_pt = p;
                    start_pt = p;
                    open = true;
                }
                PathSegment::LineTo(p) => {
                    if !open {
                        current.push(current_pt);
                        open = true;
                        start_pt = current_pt;
                    }
                    current.push(p);
                    current_pt = p;
                }
                PathSegment::CubicTo {
                    control1,
                    control2,
                    end,
                } => {
                    if !open {
                        current.push(current_pt);
                        open = true;
                        start_pt = current_pt;
                    }
                    let mut pts = Vec::new();
                    flatten_cubic(current_pt, control1, control2, end, tolerance, 0, &mut pts);
                    current.extend(pts);
                    current_pt = end;
                }
                PathSegment::QuadTo { control, end } => {
                    if !open {
                        current.push(current_pt);
                        open = true;
                        start_pt = current_pt;
                    }
                    let mut pts = Vec::new();
                    flatten_quad(current_pt, control, end, tolerance, 0, &mut pts);
                    current.extend(pts);
                    current_pt = end;
                }
                PathSegment::Close => {
                    if open {
                        current_pt = start_pt;
                        finish(&mut out, &mut current, true, &mut open);
                    }
                }
            }
        }
        finish(&mut out, &mut current, false, &mut open);
        out
    }

    pub fn bounds(&self, tolerance: f64) -> Option<([f64; 2], [f64; 2])> {
        let subs = self.flatten(tolerance);
        let mut min: Option<[f64; 2]> = None;
        let mut max: Option<[f64; 2]> = None;
        for sub in &subs {
            if let Some((lo, hi)) = sub.bounds() {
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

    pub fn length(&self, tolerance: f64) -> f64 {
        self.flatten(tolerance).iter().map(SubPath::length).sum()
    }

    /// Morph this path toward `other` by `t` in `0.0..=1.0`: both paths are
    /// flattened and resampled by arc length to a common point count, then
    /// points are linearly interpolated. Requires the same number of
    /// subpaths with matching closed flags.
    pub fn morph_to(&self, other: &Path, t: f64) -> Result<Path, String> {
        let t = t.clamp(0.0, 1.0);
        let a = self.flatten(0.25);
        let b = other.flatten(0.25);
        if a.len() != b.len() {
            return Err(format!(
                "cannot morph paths with different subpath counts ({} vs {})",
                a.len(),
                b.len()
            ));
        }
        let mut out = Path::new();
        for (sa, sb) in a.iter().zip(b.iter()) {
            if sa.closed != sb.closed {
                return Err(
                    "cannot morph paths whose corresponding subpaths differ in openness"
                        .to_string(),
                );
            }
            let count = sa.points.len().max(sb.points.len()).max(2).clamp(2, 256);
            let pa = sa.resample(count);
            let pb = sb.resample(count);
            for i in 0..count {
                let p = [
                    pa[i][0] + (pb[i][0] - pa[i][0]) * t,
                    pa[i][1] + (pb[i][1] - pa[i][1]) * t,
                ];
                if i == 0 {
                    out.move_to(p);
                } else {
                    out.line_to(p);
                }
            }
            if sa.closed {
                out.close();
            }
        }
        Ok(out)
    }
}

const KAPPA: f64 = 0.5522847498307936;

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

fn normalize(v: [f64; 2]) -> [f64; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len <= f64::EPSILON {
        [1.0, 0.0]
    } else {
        [v[0] / len, v[1] / len]
    }
}

fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn cubic_flatness(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2]) -> f64 {
    let chord = dist(p0, p3);
    if chord <= f64::EPSILON {
        return dist(p0, p1).max(dist(p0, p2));
    }
    let ux = (p3[0] - p0[0]) / chord;
    let uy = (p3[1] - p0[1]) / chord;
    let perp = |p: [f64; 2]| ((p[0] - p0[0]) * uy - (p[1] - p0[1]) * ux).abs();
    perp(p1).max(perp(p2))
}

fn flatten_cubic(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    p3: [f64; 2],
    tolerance: f64,
    depth: u32,
    out: &mut Vec<[f64; 2]>,
) {
    if depth >= 16 || cubic_flatness(p0, p1, p2, p3) <= tolerance {
        out.push(p3);
        return;
    }
    let q0 = mid(p0, p1);
    let q1 = mid(p1, p2);
    let q2 = mid(p2, p3);
    let r0 = mid(q0, q1);
    let r1 = mid(q1, q2);
    let m = mid(r0, r1);
    flatten_cubic(p0, q0, r0, m, tolerance, depth + 1, out);
    flatten_cubic(m, r1, q2, p3, tolerance, depth + 1, out);
}

fn flatten_quad(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    tolerance: f64,
    depth: u32,
    out: &mut Vec<[f64; 2]>,
) {
    // Convert to cubic and flatten.
    let c1 = [
        p0[0] + (p1[0] - p0[0]) * (2.0 / 3.0),
        p0[1] + (p1[1] - p0[1]) * (2.0 / 3.0),
    ];
    let c2 = [
        p2[0] + (p1[0] - p2[0]) * (2.0 / 3.0),
        p2[1] + (p1[1] - p2[1]) * (2.0 / 3.0),
    ];
    flatten_cubic(p0, c1, c2, p2, tolerance, depth, out);
}

/// Append an elliptical arc (used for circle/ellipse construction and SVG
/// `A` commands) as cubic segments. Angles are in radians, y-down space;
/// positive sweep goes clockwise visually (increasing angle).
pub fn append_arc(
    path: &mut Path,
    center: [f64; 2],
    rx: f64,
    ry: f64,
    start_rad: f64,
    sweep_rad: f64,
) {
    if rx <= f64::EPSILON || ry <= f64::EPSILON || sweep_rad.abs() <= f64::EPSILON {
        return;
    }
    let point_at = |a: f64| [center[0] + rx * a.cos(), center[1] + ry * a.sin()];
    let start = point_at(start_rad);
    // If the path is empty or its current end is not the arc start, move.
    let needs_move = match path.segments.last() {
        None => true,
        Some(PathSegment::MoveTo(p))
        | Some(PathSegment::LineTo(p))
        | Some(PathSegment::CubicTo { end: p, .. })
        | Some(PathSegment::QuadTo { end: p, .. }) => dist(*p, start) > 1e-9,
        Some(PathSegment::Close) => true,
    };
    if needs_move {
        path.move_to(start);
    }
    let steps = ((sweep_rad.abs() / (std::f64::consts::FRAC_PI_2)).ceil() as i64).max(1);
    for i in 0..steps {
        let a0 = start_rad + sweep_rad * i as f64 / steps as f64;
        let a1 = start_rad + sweep_rad * (i + 1) as f64 / steps as f64;
        let delta = a1 - a0;
        let k = (4.0 / 3.0) * (delta / 4.0).tan();
        let p0 = point_at(a0);
        let p3 = point_at(a1);
        let d0 = [-rx * a0.sin(), ry * a0.cos()];
        let d1 = [-rx * a1.sin(), ry * a1.cos()];
        let c1 = [p0[0] + d0[0] * k, p0[1] + d0[1] * k];
        let c2 = [p3[0] - d1[0] * k, p3[1] - d1[1] * k];
        path.cubic_to(c1, c2, p3);
    }
}

/// Trim flattened subpaths to the length fraction interval
/// `[start + offset, end + offset]` (offset wraps modulo 1.0). Fractions
/// are of each subpath's own length for open subpaths, and of the whole
/// loop for closed subpaths. Returns new subpaths (always open, since a
/// trimmed closed loop becomes an open chain unless the full loop is kept).
pub fn trim_subpaths(subpaths: &[SubPath], start: f64, end: f64, offset: f64) -> Vec<SubPath> {
    let start = start.clamp(0.0, 1.0);
    let end = end.clamp(start, 1.0);
    let offset = offset.rem_euclid(1.0);
    if start <= f64::EPSILON && end >= 1.0 - f64::EPSILON && offset <= f64::EPSILON {
        return subpaths.to_vec();
    }
    let mut out = Vec::new();
    for sub in subpaths {
        if sub.points.len() < 2 {
            continue;
        }
        let total = sub.length();
        if total <= f64::EPSILON {
            continue;
        }
        // Build the extended point list (closed loops include the wrap edge).
        let mut pts: Vec<[f64; 2]> = sub.points.clone();
        if sub.closed {
            pts.push(sub.points[0]);
        }
        let in_window = |frac: f64| -> bool {
            let shifted = (frac - offset).rem_euclid(1.0);
            shifted >= start - 1e-12 && shifted <= end + 1e-12
        };
        let mut current: Vec<[f64; 2]> = Vec::new();
        let mut pieces: Vec<SubPath> = Vec::new();
        let mut acc = 0.0;
        let windows = pts.windows(2);
        for w in windows {
            let (a, b) = (w[0], w[1]);
            let seg_len = dist(a, b);
            if seg_len <= f64::EPSILON {
                continue;
            }
            let f0 = acc / total;
            let f1 = (acc + seg_len) / total;
            // Sample boundary crossings: split the segment at window edges
            // (in shifted fraction space) so inclusion is exact.
            let mut cuts = vec![0.0f64, 1.0];
            for edge in [start, end] {
                let raw = edge + offset;
                for base in [raw - 1.0, raw, raw + 1.0] {
                    if base > f0 && base < f1 {
                        cuts.push(((base - f0) * total / seg_len).clamp(0.0, 1.0));
                    }
                }
            }
            cuts.sort_by(|x, y| x.total_cmp(y));
            cuts.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
            for cw in cuts.windows(2) {
                let (t0, t1) = (cw[0], cw[1]);
                if t1 - t0 <= f64::EPSILON {
                    continue;
                }
                let mid_frac = f0 + (f1 - f0) * (t0 + t1) / 2.0;
                let p_a = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
                let p_b = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
                if in_window(mid_frac) {
                    if current.is_empty() {
                        current.push(p_a);
                    } else if dist(*current.last().unwrap(), p_a) > 1e-9 {
                        // Discontinuity: close the previous piece.
                        if current.len() >= 2 {
                            pieces.push(SubPath::new(std::mem::take(&mut current), false));
                        } else {
                            current.clear();
                        }
                        current.push(p_a);
                    }
                    current.push(p_b);
                }
            }
            acc += seg_len;
        }
        if current.len() >= 2 {
            pieces.push(SubPath::new(current, false));
        }
        // A closed loop whose trim window crosses the loop seam is emitted as
        // two pieces (one ending at the seam, one starting there). Join them
        // back into a single continuous open chain in path order.
        if sub.closed
            && pieces.len() >= 2
            && dist(*pieces.last().unwrap().points.last().unwrap(), pts[0]) <= 1e-6
            && dist(pieces[0].points[0], pts[0]) <= 1e-6
        {
            let tail = pieces.pop().unwrap();
            let head = pieces.remove(0);
            let mut merged = tail.points;
            merged.extend_from_slice(&head.points[1..]);
            pieces.insert(0, SubPath::new(merged, false));
        }
        out.extend(pieces);
    }
    out
}

/// Parse an SVG `points` attribute value (`"x,y x,y ..."`) into points.
pub fn parse_points_list(s: &str) -> Result<Vec<[f64; 2]>, String> {
    let nums = tokenize_numbers(s)?;
    if nums.len() % 2 != 0 {
        return Err(format!(
            "points list has an odd number of coordinates ({})",
            nums.len()
        ));
    }
    Ok(nums.chunks(2).map(|c| [c[0], c[1]]).collect::<Vec<_>>())
}

fn tokenize_numbers(s: &str) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    let bytes: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_digit() || c == '.' || c == '+' || c == '-' {
            let start = i;
            if c == '+' || c == '-' {
                i += 1;
            }
            let mut seen_dot = false;
            let mut seen_digit = false;
            while i < bytes.len() {
                let cc = bytes[i];
                if cc.is_ascii_digit() {
                    seen_digit = true;
                    i += 1;
                } else if cc == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else if (cc == 'e' || cc == 'E') && seen_digit {
                    i += 1;
                    if i < bytes.len() && (bytes[i] == '+' || bytes[i] == '-') {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if !seen_digit {
                return Err(format!("invalid number at position {start} in '{s}'"));
            }
            let text: String = bytes[start..i].iter().collect();
            let v: f64 = text
                .parse()
                .map_err(|_| format!("invalid number '{text}' in '{s}'"))?;
            if !v.is_finite() {
                return Err(format!("non-finite number '{text}' in '{s}'"));
            }
            out.push(v);
        } else if c == ',' || c.is_whitespace() {
            i += 1;
        } else {
            return Err(format!(
                "unexpected character '{c}' at position {i} in points list '{s}'"
            ));
        }
    }
    Ok(out)
}

/// Parse SVG path data (`M`, `L`, `H`, `V`, `C`, `S`, `Q`, `T`, `A`, `Z`,
/// absolute and relative, with implicit repeated argument groups).
pub fn parse_svg_path(data: &str) -> Result<Path, String> {
    let chars: Vec<char> = data.chars().collect();
    let mut pos = 0usize;
    let mut path = Path::new();
    let mut current = [0.0, 0.0];
    let mut subpath_start = [0.0, 0.0];
    let mut prev_cubic_ctrl: Option<[f64; 2]> = None;
    let mut prev_quad_ctrl: Option<[f64; 2]> = None;
    let mut command: Option<char> = None;
    let mut started = false;

    fn skip_separators(chars: &[char], pos: &mut usize) {
        while *pos < chars.len() && (chars[*pos] == ',' || chars[*pos].is_whitespace()) {
            *pos += 1;
        }
    }
    fn peek_number(chars: &[char], pos: &mut usize) -> bool {
        skip_separators(chars, pos);
        if *pos >= chars.len() {
            return false;
        }
        let c = chars[*pos];
        c.is_ascii_digit() || c == '.' || c == '+' || c == '-'
    }
    fn read_number(chars: &[char], pos: &mut usize, data: &str) -> Result<f64, String> {
        skip_separators(chars, pos);
        if *pos >= chars.len() {
            return Err(format!("unexpected end of path data '{data}'"));
        }
        let start = *pos;
        if chars[*pos] == '+' || chars[*pos] == '-' {
            *pos += 1;
        }
        let mut seen_dot = false;
        let mut seen_digit = false;
        while *pos < chars.len() {
            let c = chars[*pos];
            if c.is_ascii_digit() {
                seen_digit = true;
                *pos += 1;
            } else if c == '.' && !seen_dot {
                seen_dot = true;
                *pos += 1;
            } else if (c == 'e' || c == 'E') && seen_digit {
                *pos += 1;
                if *pos < chars.len() && (chars[*pos] == '+' || chars[*pos] == '-') {
                    *pos += 1;
                }
            } else {
                break;
            }
        }
        if !seen_digit {
            return Err(format!(
                "expected a number at position {start} in path data '{data}'"
            ));
        }
        let text: String = chars[start..*pos].iter().collect();
        let v: f64 = text
            .parse()
            .map_err(|_| format!("invalid number '{text}' in path data '{data}'"))?;
        if !v.is_finite() {
            return Err(format!("non-finite number '{text}' in path data '{data}'"));
        }
        Ok(v)
    }

    loop {
        skip_separators(&chars, &mut pos);
        if pos >= chars.len() {
            break;
        }
        let c = chars[pos];
        if c.is_ascii_alphabetic() {
            command = Some(c);
            pos += 1;
            if c == 'Z' || c == 'z' {
                path.close();
                current = subpath_start;
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
                command = None;
                continue;
            }
        }
        let cmd = command.ok_or_else(|| {
            format!("path data '{data}' must start with a command letter (found '{c}')")
        })?;
        if !started && cmd != 'M' && cmd != 'm' {
            return Err(format!(
                "path data '{data}' must start with M/m (found '{cmd}')"
            ));
        }
        let rel = cmd.is_ascii_lowercase();
        let abs_pt = |v: [f64; 2], current: [f64; 2]| -> [f64; 2] {
            if rel {
                [current[0] + v[0], current[1] + v[1]]
            } else {
                v
            }
        };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                let p = abs_pt([x, y], current);
                path.move_to(p);
                current = p;
                subpath_start = p;
                started = true;
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
                // Subsequent coordinate pairs are implicit linetos.
                command = Some(if rel { 'l' } else { 'L' });
            }
            'L' => {
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                let p = abs_pt([x, y], current);
                path.line_to(p);
                current = p;
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            'H' => {
                let x = read_number(&chars, &mut pos, data)?;
                let nx = if rel { current[0] + x } else { x };
                current = [nx, current[1]];
                path.line_to(current);
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            'V' => {
                let y = read_number(&chars, &mut pos, data)?;
                let ny = if rel { current[1] + y } else { y };
                current = [current[0], ny];
                path.line_to(current);
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            'C' => {
                let x1 = read_number(&chars, &mut pos, data)?;
                let y1 = read_number(&chars, &mut pos, data)?;
                let x2 = read_number(&chars, &mut pos, data)?;
                let y2 = read_number(&chars, &mut pos, data)?;
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                let c1 = abs_pt([x1, y1], current);
                let c2 = abs_pt([x2, y2], current);
                let p = abs_pt([x, y], current);
                path.cubic_to(c1, c2, p);
                prev_cubic_ctrl = Some(c2);
                prev_quad_ctrl = None;
                current = p;
            }
            'S' => {
                let x2 = read_number(&chars, &mut pos, data)?;
                let y2 = read_number(&chars, &mut pos, data)?;
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                let c1 = match prev_cubic_ctrl {
                    Some(prev) => [2.0 * current[0] - prev[0], 2.0 * current[1] - prev[1]],
                    None => current,
                };
                let c2 = abs_pt([x2, y2], current);
                let p = abs_pt([x, y], current);
                path.cubic_to(c1, c2, p);
                prev_cubic_ctrl = Some(c2);
                prev_quad_ctrl = None;
                current = p;
            }
            'Q' => {
                let x1 = read_number(&chars, &mut pos, data)?;
                let y1 = read_number(&chars, &mut pos, data)?;
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                let c = abs_pt([x1, y1], current);
                let p = abs_pt([x, y], current);
                path.quad_to(c, p);
                prev_quad_ctrl = Some(c);
                prev_cubic_ctrl = None;
                current = p;
            }
            'T' => {
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                let c = match prev_quad_ctrl {
                    Some(prev) => [2.0 * current[0] - prev[0], 2.0 * current[1] - prev[1]],
                    None => current,
                };
                let p = abs_pt([x, y], current);
                path.quad_to(c, p);
                prev_quad_ctrl = Some(c);
                prev_cubic_ctrl = None;
                current = p;
            }
            'A' => {
                let rx = read_number(&chars, &mut pos, data)?.abs();
                let ry = read_number(&chars, &mut pos, data)?.abs();
                let xrot = read_number(&chars, &mut pos, data)?;
                let large = read_number(&chars, &mut pos, data)?;
                let sweep = read_number(&chars, &mut pos, data)?;
                let x = read_number(&chars, &mut pos, data)?;
                let y = read_number(&chars, &mut pos, data)?;
                if !(large == 0.0 || large == 1.0) || !(sweep == 0.0 || sweep == 1.0) {
                    return Err(format!(
                        "arc flags must be 0 or 1 in path data '{data}' (got large={large}, sweep={sweep})"
                    ));
                }
                let p = abs_pt([x, y], current);
                if rx <= f64::EPSILON || ry <= f64::EPSILON {
                    path.line_to(p);
                } else {
                    append_svg_arc(
                        &mut path,
                        current,
                        p,
                        rx,
                        ry,
                        xrot,
                        large != 0.0,
                        sweep != 0.0,
                    );
                }
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
                current = p;
            }
            other => {
                return Err(format!(
                    "unsupported path command '{other}' in path data '{data}'"
                ));
            }
        }
        let _ = peek_number(&chars, &mut pos);
    }
    if path.is_empty() {
        return Err(format!("empty path data '{data}'"));
    }
    Ok(path)
}

/// SVG elliptical arc (endpoint parameterization) converted to cubics and
/// appended to `path` starting from `from`.
#[allow(clippy::too_many_arguments)]
fn append_svg_arc(
    path: &mut Path,
    from: [f64; 2],
    to: [f64; 2],
    rx_in: f64,
    ry_in: f64,
    x_axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
) {
    if dist(from, to) <= f64::EPSILON {
        return;
    }
    let phi = x_axis_rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (from[0] - to[0]) / 2.0;
    let dy = (from[1] - to[1]) / 2.0;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let mut rx = rx_in;
    let mut ry = ry_in;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p).max(0.0);
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let mut factor = if den <= f64::EPSILON {
        0.0
    } else {
        (num / den).sqrt()
    };
    if large_arc == sweep {
        factor = -factor;
    }
    let cxp = factor * rx * y1p / ry;
    let cyp = factor * -ry * x1p / rx;
    let cx = cos_phi * cxp - sin_phi * cyp + (from[0] + to[0]) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (from[1] + to[1]) / 2.0;

    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = (ux * vx + uy * vy) / (((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt());
        let mut a = dot.clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut dtheta = angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f64::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f64::consts::TAU;
    }

    // Emit cubics in the rotated frame, rotating points back.
    let steps = ((dtheta.abs() / (std::f64::consts::FRAC_PI_2)).ceil() as i64).max(1);
    let rot = |p: [f64; 2]| -> [f64; 2] {
        [
            cx + cos_phi * p[0] - sin_phi * p[1],
            cy + sin_phi * p[0] + cos_phi * p[1],
        ]
    };
    let point_at = |a: f64| rot([rx * a.cos(), ry * a.sin()]);
    for i in 0..steps {
        let a0 = theta1 + dtheta * i as f64 / steps as f64;
        let a1 = theta1 + dtheta * (i + 1) as f64 / steps as f64;
        let delta = a1 - a0;
        let k = (4.0 / 3.0) * (delta / 4.0).tan();
        let p0 = point_at(a0);
        let p3 = point_at(a1);
        let d0_local = [-rx * a0.sin(), ry * a0.cos()];
        let d1_local = [-rx * a1.sin(), ry * a1.cos()];
        let to_world_dir = |v: [f64; 2]| {
            [
                cos_phi * v[0] - sin_phi * v[1],
                sin_phi * v[0] + cos_phi * v[1],
            ]
        };
        let d0 = to_world_dir(d0_local);
        let d1 = to_world_dir(d1_local);
        let c1 = [p0[0] + d0[0] * k, p0[1] + d0[1] * k];
        let c2 = [p3[0] - d1[0] * k, p3[1] - d1[1] * k];
        path.cubic_to(c1, c2, p3);
    }
}
