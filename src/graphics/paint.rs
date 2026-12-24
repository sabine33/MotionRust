//! Fill paints (solid, gradients, patterns), stroke styles, and fill rules.

use crate::lang::units::RgbaColor;

#[derive(Debug, Clone, PartialEq)]
pub struct PaintStop {
    pub offset: f64,
    pub color: RgbaColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Spread {
    #[default]
    Pad,
    Reflect,
    Repeat,
}

impl Spread {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pad" | "clamp" => Ok(Spread::Pad),
            "reflect" | "mirror" => Ok(Spread::Reflect),
            "repeat" | "wrap" => Ok(Spread::Repeat),
            other => Err(format!(
                "unsupported gradient spread '{other}'; expected pad, reflect, or repeat"
            )),
        }
    }

    pub fn apply(&self, t: f64) -> f64 {
        match self {
            Spread::Pad => t.clamp(0.0, 1.0),
            Spread::Repeat => t.rem_euclid(1.0),
            Spread::Reflect => {
                let m = t.rem_euclid(2.0);
                if m > 1.0 {
                    2.0 - m
                } else {
                    m
                }
            }
        }
    }
}

/// A paint sampled in local (object) coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(RgbaColor),
    LinearGradient {
        from: [f64; 2],
        to: [f64; 2],
        stops: Vec<PaintStop>,
        spread: Spread,
    },
    RadialGradient {
        center: [f64; 2],
        radius: f64,
        stops: Vec<PaintStop>,
        spread: Spread,
    },
    /// Two-color checkerboard pattern.
    CheckerPattern {
        cell: f64,
        color_a: RgbaColor,
        color_b: RgbaColor,
        offset: [f64; 2],
    },
    /// Two-color stripes rotated by `angle_deg`.
    StripesPattern {
        period: f64,
        duty: f64,
        angle_deg: f64,
        color_a: RgbaColor,
        color_b: RgbaColor,
        offset: [f64; 2],
    },
}

fn color_f(c: RgbaColor) -> [f64; 4] {
    [
        c.r as f64 / 255.0,
        c.g as f64 / 255.0,
        c.b as f64 / 255.0,
        c.a as f64 / 255.0,
    ]
}

pub fn sample_stops(stops: &[PaintStop], t: f64) -> [f64; 4] {
    if stops.is_empty() {
        return [0.0, 0.0, 0.0, 0.0];
    }
    if stops.len() == 1 {
        return color_f(stops[0].color);
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].offset {
        return color_f(stops[0].color);
    }
    for w in stops.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if t <= b.offset {
            let span = (b.offset - a.offset).max(f64::EPSILON);
            let k = ((t - a.offset) / span).clamp(0.0, 1.0);
            let ca = color_f(a.color);
            let cb = color_f(b.color);
            return [
                ca[0] + (cb[0] - ca[0]) * k,
                ca[1] + (cb[1] - ca[1]) * k,
                ca[2] + (cb[2] - ca[2]) * k,
                ca[3] + (cb[3] - ca[3]) * k,
            ];
        }
    }
    color_f(stops.last().unwrap().color)
}

impl Paint {
    pub fn solid(c: RgbaColor) -> Self {
        Paint::Solid(c)
    }

    pub fn as_solid(&self) -> Option<RgbaColor> {
        match self {
            Paint::Solid(c) => Some(*c),
            _ => None,
        }
    }

    /// Sample RGBA (straight alpha, each channel in `0.0..=1.0`) at local
    /// point `p`.
    pub fn sample(&self, p: [f64; 2]) -> [f64; 4] {
        match self {
            Paint::Solid(c) => color_f(*c),
            Paint::LinearGradient {
                from,
                to,
                stops,
                spread,
            } => {
                let dx = to[0] - from[0];
                let dy = to[1] - from[1];
                let len2 = dx * dx + dy * dy;
                let t = if len2 <= f64::EPSILON {
                    0.0
                } else {
                    ((p[0] - from[0]) * dx + (p[1] - from[1]) * dy) / len2
                };
                sample_stops(stops, spread.apply(t))
            }
            Paint::RadialGradient {
                center,
                radius,
                stops,
                spread,
            } => {
                let d = ((p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2)).sqrt();
                let t = if *radius > f64::EPSILON {
                    d / radius
                } else {
                    1.0
                };
                sample_stops(stops, spread.apply(t))
            }
            Paint::CheckerPattern {
                cell,
                color_a,
                color_b,
                offset,
            } => {
                let cell = cell.max(f64::EPSILON);
                let cx = ((p[0] - offset[0]) / cell).floor() as i64;
                let cy = ((p[1] - offset[1]) / cell).floor() as i64;
                if (cx + cy).rem_euclid(2) == 0 {
                    color_f(*color_a)
                } else {
                    color_f(*color_b)
                }
            }
            Paint::StripesPattern {
                period,
                duty,
                angle_deg,
                color_a,
                color_b,
                offset,
            } => {
                let period = period.max(f64::EPSILON);
                let a = angle_deg.to_radians();
                let (sin_a, cos_a) = a.sin_cos();
                let u = (p[0] - offset[0]) * cos_a + (p[1] - offset[1]) * sin_a;
                let phase = u.rem_euclid(period) / period;
                if phase < duty.clamp(0.0, 1.0) {
                    color_f(*color_a)
                } else {
                    color_f(*color_b)
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

impl LineCap {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "butt" | "none" => Ok(LineCap::Butt),
            "round" => Ok(LineCap::Round),
            "square" => Ok(LineCap::Square),
            other => Err(format!(
                "unsupported line cap '{other}'; expected butt, round, or square"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}

impl LineJoin {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "miter" | "miter-clip" => Ok(LineJoin::Miter),
            "round" => Ok(LineJoin::Round),
            "bevel" => Ok(LineJoin::Bevel),
            other => Err(format!(
                "unsupported line join '{other}'; expected miter, round, or bevel"
            )),
        }
    }
}

/// One stroke pass over a path.
#[derive(Debug, Clone, PartialEq)]
pub struct StrokePaint {
    pub paint: Paint,
    pub width: f64,
    /// Dash pattern (dash, gap, dash, gap, ...). Empty = solid.
    pub dash: Vec<f64>,
    pub dash_offset: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f64,
}

impl Default for StrokePaint {
    fn default() -> Self {
        Self {
            paint: Paint::Solid(RgbaColor::new(0, 0, 0, 255)),
            width: 1.0,
            dash: Vec::new(),
            dash_offset: 0.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        }
    }
}

impl StrokePaint {
    pub fn is_visible(&self) -> bool {
        self.width > 0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

impl FillRule {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "nonzero" | "non-zero" | "winding" => Ok(FillRule::NonZero),
            "evenodd" | "even-odd" => Ok(FillRule::EvenOdd),
            other => Err(format!(
                "unsupported fill rule '{other}'; expected nonzero or evenodd"
            )),
        }
    }
}
