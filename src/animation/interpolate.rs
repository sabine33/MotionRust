use crate::lang::units::RgbaColor;

use super::types::{Gradient, GradientStop, PathPoints, PropertyValue};

/// Generic interpolation trait for typed animatable properties.
pub trait Interpolate: Clone {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self;
    fn add(a: &Self, b: &Self) -> Self;
    fn sub(a: &Self, b: &Self) -> Self;
    fn scale(a: &Self, factor: f64) -> Self;

    fn hermite(p0: &Self, m0: &Self, p1: &Self, m1: &Self, t: f64) -> Self {
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let a = Self::add(&Self::scale(p0, h00), &Self::scale(m0, h10));
        let b = Self::add(&Self::scale(p1, h01), &Self::scale(m1, h11));
        Self::add(&a, &b)
    }

    fn catmull_rom(p0: &Self, p1: &Self, p2: &Self, p3: &Self, t: f64, tension: f64) -> Self {
        let m1 = Self::scale(&Self::sub(p2, p0), tension);
        let m2 = Self::scale(&Self::sub(p3, p1), tension);
        Self::hermite(p1, &m1, p2, &m2, t)
    }
}

impl Interpolate for f64 {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        a + (b - a) * t
    }
    fn add(a: &Self, b: &Self) -> Self {
        a + b
    }
    fn sub(a: &Self, b: &Self) -> Self {
        a - b
    }
    fn scale(a: &Self, factor: f64) -> Self {
        a * factor
    }
}

impl Interpolate for f32 {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        (*a as f64 + (*b as f64 - *a as f64) * t) as f32
    }
    fn add(a: &Self, b: &Self) -> Self {
        a + b
    }
    fn sub(a: &Self, b: &Self) -> Self {
        a - b
    }
    fn scale(a: &Self, factor: f64) -> Self {
        (*a as f64 * factor) as f32
    }
}

impl<const N: usize> Interpolate for [f64; N] {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        let mut out = [0.0; N];
        for i in 0..N {
            out[i] = f64::lerp(&a[i], &b[i], t);
        }
        out
    }
    fn add(a: &Self, b: &Self) -> Self {
        let mut out = [0.0; N];
        for i in 0..N {
            out[i] = a[i] + b[i];
        }
        out
    }
    fn sub(a: &Self, b: &Self) -> Self {
        let mut out = [0.0; N];
        for i in 0..N {
            out[i] = a[i] - b[i];
        }
        out
    }
    fn scale(a: &Self, factor: f64) -> Self {
        let mut out = [0.0; N];
        for i in 0..N {
            out[i] = a[i] * factor;
        }
        out
    }
}

impl Interpolate for RgbaColor {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        let ch = |c1: u8, c2: u8| -> u8 {
            ((c1 as f64 + (c2 as f64 - c1 as f64) * t).round()).clamp(0.0, 255.0) as u8
        };
        RgbaColor::new(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b), ch(a.a, b.a))
    }

    fn add(a: &Self, b: &Self) -> Self {
        RgbaColor::new(
            a.r.saturating_add(b.r),
            a.g.saturating_add(b.g),
            a.b.saturating_add(b.b),
            a.a.saturating_add(b.a),
        )
    }

    fn sub(a: &Self, b: &Self) -> Self {
        RgbaColor::new(
            a.r.saturating_sub(b.r),
            a.g.saturating_sub(b.g),
            a.b.saturating_sub(b.b),
            a.a.saturating_sub(b.a),
        )
    }

    fn scale(a: &Self, factor: f64) -> Self {
        let ch = |c: u8| -> u8 { ((c as f64 * factor).round()).clamp(0.0, 255.0) as u8 };
        RgbaColor::new(ch(a.r), ch(a.g), ch(a.b), ch(a.a))
    }
}

impl Interpolate for Gradient {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        let angle_deg = f32::lerp(&a.angle_deg, &b.angle_deg, t);
        let len = a.stops.len().max(b.stops.len());
        let mut stops = Vec::with_capacity(len);
        for i in 0..len {
            let sa = a
                .stops
                .get(i)
                .or_else(|| a.stops.last())
                .cloned()
                .unwrap_or(GradientStop {
                    offset: 0.0,
                    color: RgbaColor::new(0, 0, 0, 255),
                });
            let sb = b
                .stops
                .get(i)
                .or_else(|| b.stops.last())
                .cloned()
                .unwrap_or(GradientStop {
                    offset: 1.0,
                    color: RgbaColor::new(255, 255, 255, 255),
                });
            stops.push(GradientStop {
                offset: f32::lerp(&sa.offset, &sb.offset, t).clamp(0.0, 1.0),
                color: RgbaColor::lerp(&sa.color, &sb.color, t),
            });
        }
        Gradient {
            kind: if t < 0.5 { a.kind } else { b.kind },
            angle_deg,
            stops,
        }
    }

    fn add(a: &Self, _b: &Self) -> Self {
        a.clone()
    }
    fn sub(a: &Self, _b: &Self) -> Self {
        a.clone()
    }
    fn scale(a: &Self, _factor: f64) -> Self {
        a.clone()
    }
}

impl Interpolate for PathPoints {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        let count = a.points.len().max(b.points.len());
        if count == 0 {
            return PathPoints {
                points: Vec::new(),
                closed: a.closed || b.closed,
            };
        }
        let sample = |pts: &[[f64; 2]], idx: usize, total: usize| -> [f64; 2] {
            if pts.is_empty() {
                return [0.0, 0.0];
            }
            if pts.len() == total || total <= 1 {
                return pts[idx.min(pts.len() - 1)];
            }
            let pos = (idx as f64 / (total - 1) as f64) * (pts.len() - 1) as f64;
            let i0 = (pos.floor() as usize).min(pts.len() - 1);
            let i1 = (i0 + 1).min(pts.len() - 1);
            let frac = pos - i0 as f64;
            <[f64; 2]>::lerp(&pts[i0], &pts[i1], frac)
        };
        let mut points = Vec::with_capacity(count);
        for i in 0..count {
            let pa = sample(&a.points, i, count);
            let pb = sample(&b.points, i, count);
            points.push(<[f64; 2]>::lerp(&pa, &pb, t));
        }
        PathPoints {
            points,
            closed: if t < 0.5 { a.closed } else { b.closed },
        }
    }

    fn add(a: &Self, b: &Self) -> Self {
        let len = a.points.len().min(b.points.len());
        let points = (0..len)
            .map(|i| <[f64; 2]>::add(&a.points[i], &b.points[i]))
            .collect();
        PathPoints {
            points,
            closed: a.closed,
        }
    }

    fn sub(a: &Self, b: &Self) -> Self {
        let len = a.points.len().min(b.points.len());
        let points = (0..len)
            .map(|i| <[f64; 2]>::sub(&a.points[i], &b.points[i]))
            .collect();
        PathPoints {
            points,
            closed: a.closed,
        }
    }

    fn scale(a: &Self, factor: f64) -> Self {
        PathPoints {
            points: a
                .points
                .iter()
                .map(|p| <[f64; 2]>::scale(p, factor))
                .collect(),
            closed: a.closed,
        }
    }
}

impl Interpolate for PropertyValue {
    fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        match (a, b) {
            (PropertyValue::Scalar(x), PropertyValue::Scalar(y)) => {
                PropertyValue::Scalar(f64::lerp(x, y, t))
            }
            (PropertyValue::Vec2(x), PropertyValue::Vec2(y)) => {
                PropertyValue::Vec2(<[f64; 2]>::lerp(x, y, t))
            }
            (PropertyValue::Vec3(x), PropertyValue::Vec3(y)) => {
                PropertyValue::Vec3(<[f64; 3]>::lerp(x, y, t))
            }
            (PropertyValue::Vec4(x), PropertyValue::Vec4(y)) => {
                PropertyValue::Vec4(<[f64; 4]>::lerp(x, y, t))
            }
            (PropertyValue::Color(x), PropertyValue::Color(y)) => {
                PropertyValue::Color(RgbaColor::lerp(x, y, t))
            }
            (PropertyValue::Gradient(x), PropertyValue::Gradient(y)) => {
                PropertyValue::Gradient(Gradient::lerp(x, y, t))
            }
            (PropertyValue::Path(x), PropertyValue::Path(y)) => {
                PropertyValue::Path(PathPoints::lerp(x, y, t))
            }
            _ => {
                if t < 0.5 {
                    a.clone()
                } else {
                    b.clone()
                }
            }
        }
    }

    fn add(a: &Self, b: &Self) -> Self {
        match (a, b) {
            (PropertyValue::Scalar(x), PropertyValue::Scalar(y)) => PropertyValue::Scalar(x + y),
            (PropertyValue::Vec2(x), PropertyValue::Vec2(y)) => {
                PropertyValue::Vec2(<[f64; 2]>::add(x, y))
            }
            (PropertyValue::Vec3(x), PropertyValue::Vec3(y)) => {
                PropertyValue::Vec3(<[f64; 3]>::add(x, y))
            }
            (PropertyValue::Vec4(x), PropertyValue::Vec4(y)) => {
                PropertyValue::Vec4(<[f64; 4]>::add(x, y))
            }
            (PropertyValue::Color(x), PropertyValue::Color(y)) => {
                PropertyValue::Color(RgbaColor::add(x, y))
            }
            (PropertyValue::Path(x), PropertyValue::Path(y)) => {
                PropertyValue::Path(PathPoints::add(x, y))
            }
            _ => a.clone(),
        }
    }

    fn sub(a: &Self, b: &Self) -> Self {
        match (a, b) {
            (PropertyValue::Scalar(x), PropertyValue::Scalar(y)) => PropertyValue::Scalar(x - y),
            (PropertyValue::Vec2(x), PropertyValue::Vec2(y)) => {
                PropertyValue::Vec2(<[f64; 2]>::sub(x, y))
            }
            (PropertyValue::Vec3(x), PropertyValue::Vec3(y)) => {
                PropertyValue::Vec3(<[f64; 3]>::sub(x, y))
            }
            (PropertyValue::Vec4(x), PropertyValue::Vec4(y)) => {
                PropertyValue::Vec4(<[f64; 4]>::sub(x, y))
            }
            (PropertyValue::Color(x), PropertyValue::Color(y)) => {
                PropertyValue::Color(RgbaColor::sub(x, y))
            }
            (PropertyValue::Path(x), PropertyValue::Path(y)) => {
                PropertyValue::Path(PathPoints::sub(x, y))
            }
            _ => a.clone(),
        }
    }

    fn scale(a: &Self, factor: f64) -> Self {
        match a {
            PropertyValue::Scalar(x) => PropertyValue::Scalar(x * factor),
            PropertyValue::Vec2(x) => PropertyValue::Vec2(<[f64; 2]>::scale(x, factor)),
            PropertyValue::Vec3(x) => PropertyValue::Vec3(<[f64; 3]>::scale(x, factor)),
            PropertyValue::Vec4(x) => PropertyValue::Vec4(<[f64; 4]>::scale(x, factor)),
            PropertyValue::Color(x) => PropertyValue::Color(RgbaColor::scale(x, factor)),
            PropertyValue::Path(x) => PropertyValue::Path(PathPoints::scale(x, factor)),
            PropertyValue::Gradient(g) => PropertyValue::Gradient(g.clone()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepPosition {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
    pub initial_velocity: f64,
}

impl Default for SpringParams {
    fn default() -> Self {
        Self {
            stiffness: 180.0,
            damping: 18.0,
            mass: 1.0,
            initial_velocity: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DampedOscillationParams {
    pub amplitude: f64,
    pub frequency_hz: f64,
    pub decay: f64,
    pub phase_rad: f64,
}

impl Default for DampedOscillationParams {
    fn default() -> Self {
        Self {
            amplitude: 1.0,
            frequency_hz: 3.0,
            decay: 4.0,
            phase_rad: 0.0,
        }
    }
}

/// Supported interpolation modes across all keyframe and curve types.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InterpolationMode {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    EaseInCubic,
    EaseOutCubic,
    EaseInOutCubic,
    Smoothstep,
    CubicBezier { x1: f64, y1: f64, x2: f64, y2: f64 },
    Step { steps: u32, position: StepPosition },
    Discrete,
    Hermite,
    CatmullRom { tension: f64 },
    Spring(SpringParams),
    DampedOscillation(DampedOscillationParams),
}

impl InterpolationMode {
    /// Lenient parse: unknown names fall back to linear.
    pub fn parse(name: &str) -> Self {
        Self::try_parse(name).unwrap_or(Self::Linear)
    }

    /// Strict parse: `None` when `name` is not a known easing.
    pub fn try_parse(name: &str) -> Option<Self> {
        let s = name.trim().to_ascii_lowercase();
        if let Some(inner) = s
            .strip_prefix("cubic-bezier(")
            .and_then(|r| r.strip_suffix(')'))
        {
            let parts: Vec<f64> = inner
                .split(',')
                .filter_map(|p| p.trim().parse::<f64>().ok())
                .collect();
            if parts.len() == 4 {
                return Some(Self::CubicBezier {
                    x1: parts[0].clamp(0.0, 1.0),
                    y1: parts[1],
                    x2: parts[2].clamp(0.0, 1.0),
                    y2: parts[3],
                });
            }
        }
        if let Some(inner) = s.strip_prefix("step(").and_then(|r| r.strip_suffix(')')) {
            let parts: Vec<&str> = inner.split(',').collect();
            let steps = parts
                .first()
                .and_then(|p| p.trim().parse::<u32>().ok())
                .unwrap_or(1)
                .max(1);
            let pos = match parts.get(1).map(|p| p.trim()) {
                Some("start") => StepPosition::Start,
                _ => StepPosition::End,
            };
            return Some(Self::Step {
                steps,
                position: pos,
            });
        }
        Some(match s.as_str() {
            "linear" => Self::Linear,
            "ease-in" | "ease_in" => Self::EaseIn,
            "ease-out" | "ease_out" => Self::EaseOut,
            "ease-in-out" | "ease_in_out" => Self::EaseInOut,
            "ease-in-cubic" | "ease_in_cubic" => Self::EaseInCubic,
            "ease-out-cubic" | "ease_out_cubic" => Self::EaseOutCubic,
            "ease-in-out-cubic" | "ease_in_out_cubic" => Self::EaseInOutCubic,
            "smoothstep" => Self::Smoothstep,
            "step-start" | "step_start" => Self::Step {
                steps: 1,
                position: StepPosition::Start,
            },
            "step-end" | "step_end" => Self::Step {
                steps: 1,
                position: StepPosition::End,
            },
            "discrete" | "hold" | "constant" => Self::Discrete,
            "hermite" => Self::Hermite,
            "catmull-rom" | "catmull_rom" => Self::CatmullRom { tension: 0.5 },
            "spring" => Self::Spring(SpringParams::default()),
            "damped-oscillation" | "damped_oscillation" | "oscillate" => {
                Self::DampedOscillation(DampedOscillationParams::default())
            }
            _ => return None,
        })
    }
}

/// Optional tangent / Bézier handle on a keyframe.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeHandle<T> {
    pub in_tangent: Option<T>,
    pub out_tangent: Option<T>,
    pub bezier_in: Option<[f64; 2]>,
    pub bezier_out: Option<[f64; 2]>,
}

impl<T> Default for KeyframeHandle<T> {
    fn default() -> Self {
        Self {
            in_tangent: None,
            out_tangent: None,
            bezier_in: None,
            bezier_out: None,
        }
    }
}

/// A typed keyframe at a specific timestamp in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Keyframe<T> {
    pub time_seconds: f64,
    pub value: T,
    pub interpolation: InterpolationMode,
    pub handles: KeyframeHandle<T>,
}

impl<T> Keyframe<T> {
    pub fn new(time_seconds: f64, value: T, interpolation: InterpolationMode) -> Self {
        Self {
            time_seconds,
            value,
            interpolation,
            handles: KeyframeHandle::default(),
        }
    }
}

/// Deterministic cubic Bézier easing solver: solves `x(u) = t` then returns `y(u)`.
pub fn cubic_bezier_solve(t: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }

    let sample = |u: f64, p1: f64, p2: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
    };
    let sample_deriv = |u: f64, p1: f64, p2: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
    };

    let mut u = t;
    for _ in 0..8 {
        let err = sample(u, x1, x2) - t;
        if err.abs() < 1e-7 {
            return sample(u, y1, y2);
        }
        let d = sample_deriv(u, x1, x2);
        if d.abs() < 1e-7 {
            break;
        }
        u = (u - err / d).clamp(0.0, 1.0);
    }

    let mut lo = 0.0;
    let mut hi = 1.0;
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        let x = sample(mid, x1, x2);
        if (x - t).abs() < 1e-7 {
            return sample(mid, y1, y2);
        }
        if x < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    sample(0.5 * (lo + hi), y1, y2)
}

/// Analytical closed-form damped harmonic oscillator: returns normalized progress `0 -> 1` at `elapsed_seconds`.
pub fn eval_spring_progress(elapsed_seconds: f64, params: SpringParams) -> f64 {
    if elapsed_seconds <= 0.0 {
        return 0.0;
    }
    let m = params.mass.max(1e-6);
    let k = params.stiffness.max(1e-6);
    let c = params.damping.max(0.0);
    let omega0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    // Solve displacement x(t) from equilibrium (0 = start, 1 = target), initial y0 = -1.0, v0 = initial_velocity
    let y0 = -1.0;
    let v0 = params.initial_velocity;

    let y = if zeta < 1.0 - 1e-6 {
        let omega_d = omega0 * (1.0 - zeta * zeta).sqrt();
        let a = y0;
        let b = (zeta * omega0 * y0 + v0) / omega_d;
        (-zeta * omega0 * elapsed_seconds).exp()
            * (a * (omega_d * elapsed_seconds).cos() + b * (omega_d * elapsed_seconds).sin())
    } else if (zeta - 1.0).abs() <= 1e-6 {
        let a = y0;
        let b = v0 + omega0 * y0;
        (-omega0 * elapsed_seconds).exp() * (a + b * elapsed_seconds)
    } else {
        let sq = (zeta * zeta - 1.0).sqrt();
        let r1 = -omega0 * (zeta - sq);
        let r2 = -omega0 * (zeta + sq);
        let c1 = (v0 - r2 * y0) / (r1 - r2);
        let c2 = y0 - c1;
        c1 * (r1 * elapsed_seconds).exp() + c2 * (r2 * elapsed_seconds).exp()
    };

    1.0 + y
}

/// Analytical closed-form damped oscillation settling from `0.0` toward `1.0`.
pub fn eval_damped_oscillation_progress(
    elapsed_seconds: f64,
    duration_seconds: f64,
    params: DampedOscillationParams,
) -> f64 {
    if elapsed_seconds <= 0.0 {
        return 0.0;
    }
    let norm_t = if duration_seconds > 0.0 {
        (elapsed_seconds / duration_seconds).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let omega = std::f64::consts::TAU * params.frequency_hz;
    let env = (-params.decay.max(0.0) * elapsed_seconds).exp();
    let osc = params.amplitude * env * (omega * elapsed_seconds + params.phase_rad).cos();
    let base_at_zero = params.amplitude * params.phase_rad.cos();
    let settle = if base_at_zero.abs() > 1e-9 {
        1.0 - osc / base_at_zero
    } else {
        norm_t + osc
    };
    if norm_t >= 1.0 && env < 1e-4 {
        1.0
    } else {
        settle
    }
}

/// Evaluates scalar easing/timing function `t in [0, 1] -> progress`.
pub fn eval_easing_scalar(t: f64, mode: InterpolationMode, elapsed: f64, duration: f64) -> f64 {
    let u = t.clamp(0.0, 1.0);
    match mode {
        InterpolationMode::Linear
        | InterpolationMode::Hermite
        | InterpolationMode::CatmullRom { .. } => u,
        InterpolationMode::EaseIn => u * u,
        InterpolationMode::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
        InterpolationMode::EaseInOut => {
            if u < 0.5 {
                2.0 * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(2) / 2.0
            }
        }
        InterpolationMode::EaseInCubic => u * u * u,
        InterpolationMode::EaseOutCubic => 1.0 - (1.0 - u).powi(3),
        InterpolationMode::EaseInOutCubic => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
            }
        }
        InterpolationMode::Smoothstep => u * u * (3.0 - 2.0 * u),
        InterpolationMode::CubicBezier { x1, y1, x2, y2 } => cubic_bezier_solve(u, x1, y1, x2, y2),
        InterpolationMode::Step { steps, position } => {
            let n = steps.max(1) as f64;
            match position {
                StepPosition::Start => {
                    if u >= 1.0 {
                        1.0
                    } else {
                        ((u * n).floor() + 1.0).min(n) / n
                    }
                }
                StepPosition::End => ((u * n).floor() / n).clamp(0.0, 1.0),
            }
        }
        InterpolationMode::Discrete => {
            if u >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        InterpolationMode::Spring(params) => eval_spring_progress(elapsed, params),
        InterpolationMode::DampedOscillation(params) => {
            eval_damped_oscillation_progress(elapsed, duration, params)
        }
    }
}

/// Evaluates a sorted slice of typed keyframes deterministically at `time_seconds`.
pub fn eval_keyframes<T: Interpolate>(keyframes: &[Keyframe<T>], time_seconds: f64) -> Option<T> {
    if keyframes.is_empty() {
        return None;
    }
    if keyframes.len() == 1 || time_seconds <= keyframes[0].time_seconds {
        return Some(keyframes[0].value.clone());
    }
    let last_idx = keyframes.len() - 1;
    if time_seconds >= keyframes[last_idx].time_seconds {
        return Some(keyframes[last_idx].value.clone());
    }

    // Binary search for segment [i, i + 1]
    let pos = keyframes.partition_point(|kf| kf.time_seconds <= time_seconds);
    let i = pos.saturating_sub(1).min(last_idx - 1);
    let k0 = &keyframes[i];
    let k1 = &keyframes[i + 1];
    let dt = (k1.time_seconds - k0.time_seconds).max(1e-9);
    let elapsed = (time_seconds - k0.time_seconds).max(0.0);
    let raw_t = (elapsed / dt).clamp(0.0, 1.0);

    // Check segment-level Bézier handles if present on keyframes
    let mode = match (k0.handles.bezier_out, k1.handles.bezier_in) {
        (Some([x1, y1]), Some([x2, y2])) => InterpolationMode::CubicBezier {
            x1: x1.clamp(0.0, 1.0),
            y1,
            x2: x2.clamp(0.0, 1.0),
            y2,
        },
        _ => k0.interpolation,
    };

    match mode {
        InterpolationMode::Discrete => Some(k0.value.clone()),
        InterpolationMode::Hermite => {
            let zero = T::scale(&k0.value, 0.0);
            let m0 = k0
                .handles
                .out_tangent
                .clone()
                .unwrap_or_else(|| T::sub(&k1.value, &k0.value));
            let m1 = k1
                .handles
                .in_tangent
                .clone()
                .unwrap_or_else(|| T::sub(&k1.value, &k0.value));
            let _ = zero;
            Some(T::hermite(&k0.value, &m0, &k1.value, &m1, raw_t))
        }
        InterpolationMode::CatmullRom { tension } => {
            let p0 = if i > 0 {
                &keyframes[i - 1].value
            } else {
                &k0.value
            };
            let p3 = if i + 2 < keyframes.len() {
                &keyframes[i + 2].value
            } else {
                &k1.value
            };
            Some(T::catmull_rom(p0, &k0.value, &k1.value, p3, raw_t, tension))
        }
        other => {
            let eased = eval_easing_scalar(raw_t, other, elapsed, dt);
            Some(T::lerp(&k0.value, &k1.value, eased))
        }
    }
}
