use serde::{de, Deserialize, Deserializer};
use std::fmt;

/// A spatial length with explicit unit semantics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Px(f64),
    Percent(f64),
    Normalized(f64),
}

impl Length {
    pub fn parse_str(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err("empty length value".to_string());
        }
        if let Some(num) = trimmed.strip_suffix("px") {
            let v: f64 = num
                .trim()
                .parse()
                .map_err(|_| format!("invalid pixel length '{s}'"))?;
            if !v.is_finite() {
                return Err(format!("non-finite pixel length '{s}'"));
            }
            return Ok(Length::Px(v));
        }
        if let Some(num) = trimmed.strip_suffix('%') {
            let v: f64 = num
                .trim()
                .parse()
                .map_err(|_| format!("invalid percentage length '{s}'"))?;
            if !v.is_finite() {
                return Err(format!("non-finite percentage length '{s}'"));
            }
            return Ok(Length::Percent(v));
        }
        if let Some(num) = trimmed.strip_suffix("norm") {
            let v: f64 = num
                .trim()
                .parse()
                .map_err(|_| format!("invalid normalized length '{s}'"))?;
            if !v.is_finite() {
                return Err(format!("non-finite normalized length '{s}'"));
            }
            return Ok(Length::Normalized(v));
        }
        if let Some(num) = trimmed.strip_suffix('n') {
            let v: f64 = num
                .trim()
                .parse()
                .map_err(|_| format!("invalid normalized length '{s}'"))?;
            if !v.is_finite() {
                return Err(format!("non-finite normalized length '{s}'"));
            }
            return Ok(Length::Normalized(v));
        }
        if let Some(inner) = trimmed
            .strip_prefix("norm(")
            .and_then(|r| r.strip_suffix(')'))
        {
            let v: f64 = inner
                .trim()
                .parse()
                .map_err(|_| format!("invalid normalized length '{s}'"))?;
            if !v.is_finite() {
                return Err(format!("non-finite normalized length '{s}'"));
            }
            return Ok(Length::Normalized(v));
        }
        let v: f64 = trimmed
            .parse()
            .map_err(|_| format!("invalid length '{s}'; expected px, %, or norm"))?;
        if !v.is_finite() {
            return Err(format!("non-finite length '{s}'"));
        }
        Ok(Length::Px(v))
    }

    pub fn resolve(&self, reference_px: f64) -> f64 {
        match *self {
            Length::Px(v) => v,
            Length::Percent(p) => (p / 100.0) * reference_px,
            Length::Normalized(n) => n * reference_px,
        }
    }
}

impl fmt::Display for Length {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Length::Px(v) => write!(f, "{v}px"),
            Length::Percent(v) => write!(f, "{v}%"),
            Length::Normalized(v) => write!(f, "{v}norm"),
        }
    }
}

impl<'de> Deserialize<'de> for Length {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct LengthVisitor;
        impl<'de> de::Visitor<'de> for LengthVisitor {
            type Value = Length;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number or length string (e.g. 100px, 50%, 0.5norm)")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Length, E> {
                Ok(Length::Px(v as f64))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Length, E> {
                Ok(Length::Px(v as f64))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Length, E> {
                if !v.is_finite() {
                    return Err(E::custom("non-finite length"));
                }
                Ok(Length::Px(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Length, E> {
                Length::parse_str(v).map_err(E::custom)
            }
        }
        deserializer.deserialize_any(LengthVisitor)
    }
}

/// A 2D/3D coordinate supporting `[x, y]`, `[x, y, z]`, or `{ x, y, z? }`.
/// Existing 2D code keeps using `x`/`y`; 3D objects use the optional `z`
/// (default `0px`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coord2 {
    pub x: Length,
    pub y: Length,
    pub z: Length,
}

impl Coord2 {
    pub fn resolve(&self, width: f64, height: f64) -> [f64; 2] {
        [self.x.resolve(width), self.y.resolve(height)]
    }

    /// Resolve all three axes. `z` is in world pixels (percentages resolve
    /// against `depth_ref`).
    pub fn resolve3(&self, width: f64, height: f64, depth_ref: f64) -> [f64; 3] {
        [
            self.x.resolve(width),
            self.y.resolve(height),
            self.z.resolve(depth_ref),
        ]
    }
}

impl<'de> Deserialize<'de> for Coord2 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Arr2([Length; 2]),
            Arr3([Length; 3]),
            Obj {
                x: Length,
                y: Length,
                #[serde(default)]
                z: Option<Length>,
            },
        }
        match Helper::deserialize(deserializer)? {
            Helper::Arr2([x, y]) => Ok(Coord2 {
                x,
                y,
                z: Length::Px(0.0),
            }),
            Helper::Arr3([x, y, z]) => Ok(Coord2 { x, y, z }),
            Helper::Obj { x, y, z } => Ok(Coord2 {
                x,
                y,
                z: z.unwrap_or(Length::Px(0.0)),
            }),
        }
    }
}

/// A 2D size supporting `[w, h]`, `{ width, height }`, or `{ w, h }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size2 {
    pub width: Length,
    pub height: Length,
}

impl Size2 {
    pub fn resolve(&self, ref_width: f64, ref_height: f64) -> [f64; 2] {
        [
            self.width.resolve(ref_width),
            self.height.resolve(ref_height),
        ]
    }
}

impl<'de> Deserialize<'de> for Size2 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Arr([Length; 2]),
            Long { width: Length, height: Length },
            Short { w: Length, h: Length },
        }
        match Helper::deserialize(deserializer)? {
            Helper::Arr([width, height]) => Ok(Size2 { width, height }),
            Helper::Long { width, height } => Ok(Size2 { width, height }),
            Helper::Short { w, h } => Ok(Size2 {
                width: w,
                height: h,
            }),
        }
    }
}

/// Scale factor supporting uniform scalar, percentage string, `[sx, sy]`,
/// `[sx, sy, sz]`, or `{ x, y, z? }`. 2D code keeps using `x`/`y`; `z`
/// defaults to `1.0` (or the uniform scalar when a scalar is given).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale2 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Default for Scale2 {
    fn default() -> Self {
        Self {
            x: 1.0,
            y: 1.0,
            z: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ScaleScalar(f64);

impl<'de> Deserialize<'de> for ScaleScalar {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = ScaleScalar;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a scale number or percentage string (e.g. 1.5 or 150%)")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<ScaleScalar, E> {
                Ok(ScaleScalar(v as f64))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<ScaleScalar, E> {
                Ok(ScaleScalar(v as f64))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<ScaleScalar, E> {
                if !v.is_finite() {
                    return Err(E::custom("non-finite scale"));
                }
                Ok(ScaleScalar(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<ScaleScalar, E> {
                let s = v.trim();
                if let Some(p) = s.strip_suffix('%') {
                    let n: f64 = p
                        .trim()
                        .parse()
                        .map_err(|_| E::custom(format!("invalid scale '{v}'")))?;
                    if !n.is_finite() {
                        return Err(E::custom("non-finite scale"));
                    }
                    return Ok(ScaleScalar(n / 100.0));
                }
                let n: f64 = s
                    .parse()
                    .map_err(|_| E::custom(format!("invalid scale '{v}'")))?;
                if !n.is_finite() {
                    return Err(E::custom("non-finite scale"));
                }
                Ok(ScaleScalar(n))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

impl<'de> Deserialize<'de> for Scale2 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Uniform(ScaleScalar),
            Arr2([ScaleScalar; 2]),
            Arr3([ScaleScalar; 3]),
            Obj {
                x: ScaleScalar,
                y: ScaleScalar,
                #[serde(default)]
                z: Option<ScaleScalar>,
            },
        }
        match Helper::deserialize(deserializer)? {
            Helper::Uniform(s) => Ok(Scale2 {
                x: s.0,
                y: s.0,
                z: s.0,
            }),
            Helper::Arr2([x, y]) => Ok(Scale2 {
                x: x.0,
                y: y.0,
                z: 1.0,
            }),
            Helper::Arr3([x, y, z]) => Ok(Scale2 {
                x: x.0,
                y: y.0,
                z: z.0,
            }),
            Helper::Obj { x, y, z } => Ok(Scale2 {
                x: x.0,
                y: y.0,
                z: z.map(|v| v.0).unwrap_or(1.0),
            }),
        }
    }
}

/// 3D rotation helper accepting either a scalar angle (Z rotation, fully
/// backwards compatible with 2D `rotation: 30`) or `[rx, ry, rz]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rotation3 {
    pub x: Angle,
    pub y: Angle,
    pub z: Angle,
}

impl Rotation3 {
    pub fn from_z(z: Angle) -> Self {
        Self {
            x: Angle::Degrees(0.0),
            y: Angle::Degrees(0.0),
            z,
        }
    }

    pub fn to_degrees_array(&self) -> [f64; 3] {
        [
            self.x.to_degrees(),
            self.y.to_degrees(),
            self.z.to_degrees(),
        ]
    }
}

impl<'de> Deserialize<'de> for Rotation3 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Scalar(Angle),
            Arr([Angle; 3]),
        }
        match Helper::deserialize(deserializer)? {
            Helper::Scalar(a) => Ok(Rotation3::from_z(a)),
            Helper::Arr([x, y, z]) => Ok(Rotation3 { x, y, z }),
        }
    }
}

/// Angle supporting degrees (`deg` or bare number), radians (`rad`), and turns (`turn`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Angle {
    Degrees(f64),
    Radians(f64),
    Turns(f64),
}

impl Angle {
    pub fn parse_str(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        if let Some(v) = trimmed.strip_suffix("deg") {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid degree angle '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite angle '{s}'"));
            }
            return Ok(Angle::Degrees(n));
        }
        if let Some(v) = trimmed.strip_suffix("rad") {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid radian angle '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite angle '{s}'"));
            }
            return Ok(Angle::Radians(n));
        }
        if let Some(v) = trimmed.strip_suffix("turn") {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid turn angle '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite angle '{s}'"));
            }
            return Ok(Angle::Turns(n));
        }
        let n: f64 = trimmed
            .parse()
            .map_err(|_| format!("invalid angle '{s}'; expected deg, rad, or turn"))?;
        if !n.is_finite() {
            return Err(format!("non-finite angle '{s}'"));
        }
        Ok(Angle::Degrees(n))
    }

    pub fn to_degrees(&self) -> f64 {
        match *self {
            Angle::Degrees(d) => d,
            Angle::Radians(r) => r.to_degrees(),
            Angle::Turns(t) => t * 360.0,
        }
    }

    pub fn to_radians(&self) -> f64 {
        match *self {
            Angle::Degrees(d) => d.to_radians(),
            Angle::Radians(r) => r,
            Angle::Turns(t) => t * std::f64::consts::TAU,
        }
    }
}

impl<'de> Deserialize<'de> for Angle {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = Angle;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an angle number (degrees) or string (e.g. 45deg, 1.5rad, 0.25turn)")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Angle, E> {
                Ok(Angle::Degrees(v as f64))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Angle, E> {
                Ok(Angle::Degrees(v as f64))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Angle, E> {
                if !v.is_finite() {
                    return Err(E::custom("non-finite angle"));
                }
                Ok(Angle::Degrees(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Angle, E> {
                Angle::parse_str(v).map_err(E::custom)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Time value supporting seconds (`s` or bare number), milliseconds (`ms`), minutes (`m`/`min`), and frames (`f`/`frames`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimeValue {
    Seconds(f64),
    Milliseconds(f64),
    Minutes(f64),
    Frames(f64),
}

impl TimeValue {
    pub fn parse_str(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err("empty time value".to_string());
        }
        if let Some(v) = trimmed.strip_suffix("ms") {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid millisecond time '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite time '{s}'"));
            }
            return Ok(TimeValue::Milliseconds(n));
        }
        if let Some(v) = trimmed.strip_suffix("min") {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid minute time '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite time '{s}'"));
            }
            return Ok(TimeValue::Minutes(n));
        }
        if let Some(v) = trimmed.strip_suffix("frames") {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid frame time '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite time '{s}'"));
            }
            return Ok(TimeValue::Frames(n));
        }
        if let Some(v) = trimmed.strip_suffix('s') {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid second time '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite time '{s}'"));
            }
            return Ok(TimeValue::Seconds(n));
        }
        if let Some(v) = trimmed.strip_suffix('m') {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid minute time '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite time '{s}'"));
            }
            return Ok(TimeValue::Minutes(n));
        }
        if let Some(v) = trimmed.strip_suffix('f') {
            let n: f64 = v
                .trim()
                .parse()
                .map_err(|_| format!("invalid frame time '{s}'"))?;
            if !n.is_finite() {
                return Err(format!("non-finite time '{s}'"));
            }
            return Ok(TimeValue::Frames(n));
        }
        let n: f64 = trimmed
            .parse()
            .map_err(|_| format!("invalid time '{s}'; expected s, ms, m, or f"))?;
        if !n.is_finite() {
            return Err(format!("non-finite time '{s}'"));
        }
        Ok(TimeValue::Seconds(n))
    }

    pub fn resolve_seconds(&self, fps: f64) -> f64 {
        match *self {
            TimeValue::Seconds(s) => s,
            TimeValue::Milliseconds(ms) => ms / 1000.0,
            TimeValue::Minutes(m) => m * 60.0,
            TimeValue::Frames(f) => {
                if fps > 0.0 {
                    f / fps
                } else {
                    0.0
                }
            }
        }
    }
}

impl fmt::Display for TimeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimeValue::Seconds(s) => write!(f, "{s}s"),
            TimeValue::Milliseconds(ms) => write!(f, "{ms}ms"),
            TimeValue::Minutes(m) => write!(f, "{m}m"),
            TimeValue::Frames(fr) => write!(f, "{fr}f"),
        }
    }
}

impl<'de> Deserialize<'de> for TimeValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = TimeValue;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a time number (seconds) or string (e.g. 5s, 500ms, 1.5m, 150f)")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<TimeValue, E> {
                Ok(TimeValue::Seconds(v as f64))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<TimeValue, E> {
                Ok(TimeValue::Seconds(v as f64))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<TimeValue, E> {
                if !v.is_finite() {
                    return Err(E::custom("non-finite time"));
                }
                Ok(TimeValue::Seconds(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<TimeValue, E> {
                TimeValue::parse_str(v).map_err(E::custom)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Opacity supporting `0.0..=1.0` or percentage `0%..=100%`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OpacityValue {
    Unit(f64),
    Percent(f64),
}

impl OpacityValue {
    pub fn to_unit(&self) -> f64 {
        match *self {
            OpacityValue::Unit(u) => u,
            OpacityValue::Percent(p) => p / 100.0,
        }
    }

    pub fn is_in_range(&self) -> bool {
        let u = self.to_unit();
        u.is_finite() && (0.0..=1.0).contains(&u)
    }
}

impl<'de> Deserialize<'de> for OpacityValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl<'de> de::Visitor<'de> for Visitor {
            type Value = OpacityValue;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an opacity number (0.0..=1.0) or percentage (0%..=100%)")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<OpacityValue, E> {
                Ok(OpacityValue::Unit(v as f64))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<OpacityValue, E> {
                Ok(OpacityValue::Unit(v as f64))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<OpacityValue, E> {
                if !v.is_finite() {
                    return Err(E::custom("non-finite opacity"));
                }
                Ok(OpacityValue::Unit(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<OpacityValue, E> {
                let s = v.trim();
                if let Some(p) = s.strip_suffix('%') {
                    let n: f64 = p
                        .trim()
                        .parse()
                        .map_err(|_| E::custom(format!("invalid opacity '{v}'")))?;
                    if !n.is_finite() {
                        return Err(E::custom("non-finite opacity"));
                    }
                    return Ok(OpacityValue::Percent(n));
                }
                let n: f64 = s
                    .parse()
                    .map_err(|_| E::custom(format!("invalid opacity '{v}'")))?;
                if !n.is_finite() {
                    return Err(E::custom("non-finite opacity"));
                }
                Ok(OpacityValue::Unit(n))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Anchor or pivot point supporting `[x, y]`, `{ x, y }`, or named presets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnchorPoint {
    pub x: Length,
    pub y: Length,
}

impl AnchorPoint {
    pub fn top_left() -> Self {
        Self {
            x: Length::Normalized(0.0),
            y: Length::Normalized(0.0),
        }
    }

    pub fn center() -> Self {
        Self {
            x: Length::Normalized(0.5),
            y: Length::Normalized(0.5),
        }
    }

    pub fn parse_named(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "top-left" | "top_left" => Ok(Self {
                x: Length::Normalized(0.0),
                y: Length::Normalized(0.0),
            }),
            "top" | "top-center" | "top_center" => Ok(Self {
                x: Length::Normalized(0.5),
                y: Length::Normalized(0.0),
            }),
            "top-right" | "top_right" => Ok(Self {
                x: Length::Normalized(1.0),
                y: Length::Normalized(0.0),
            }),
            "left" | "center-left" | "center_left" => Ok(Self {
                x: Length::Normalized(0.0),
                y: Length::Normalized(0.5),
            }),
            "center" | "middle" => Ok(Self::center()),
            "right" | "center-right" | "center_right" => Ok(Self {
                x: Length::Normalized(1.0),
                y: Length::Normalized(0.5),
            }),
            "bottom-left" | "bottom_left" => Ok(Self {
                x: Length::Normalized(0.0),
                y: Length::Normalized(1.0),
            }),
            "bottom" | "bottom-center" | "bottom_center" => Ok(Self {
                x: Length::Normalized(0.5),
                y: Length::Normalized(1.0),
            }),
            "bottom-right" | "bottom_right" => Ok(Self {
                x: Length::Normalized(1.0),
                y: Length::Normalized(1.0),
            }),
            _ => Err(format!("unknown anchor/pivot preset '{s}'")),
        }
    }

    pub fn resolve(&self, ref_width: f64, ref_height: f64) -> [f64; 2] {
        [self.x.resolve(ref_width), self.y.resolve(ref_height)]
    }
}

impl<'de> Deserialize<'de> for AnchorPoint {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Helper {
            Named(String),
            Arr([Length; 2]),
            Obj { x: Length, y: Length },
        }
        match Helper::deserialize(deserializer)? {
            Helper::Named(s) => AnchorPoint::parse_named(&s).map_err(de::Error::custom),
            Helper::Arr([x, y]) => Ok(AnchorPoint { x, y }),
            Helper::Obj { x, y } => Ok(AnchorPoint { x, y }),
        }
    }
}

/// Concrete RGBA color in 8-bit sRGB channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        if let Some(hex) = trimmed.strip_prefix('#') {
            return match hex.len() {
                3 => {
                    let r = u8::from_str_radix(&hex[0..1], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    let g = u8::from_str_radix(&hex[1..2], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    let b = u8::from_str_radix(&hex[2..3], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    Ok(Self::new(r * 17, g * 17, b * 17, 255))
                }
                4 => {
                    let r = u8::from_str_radix(&hex[0..1], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    let g = u8::from_str_radix(&hex[1..2], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    let b = u8::from_str_radix(&hex[2..3], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    let a = u8::from_str_radix(&hex[3..4], 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    Ok(Self::new(r * 17, g * 17, b * 17, a * 17))
                }
                6 => {
                    let n = u32::from_str_radix(hex, 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    Ok(Self::new(
                        ((n >> 16) & 0xff) as u8,
                        ((n >> 8) & 0xff) as u8,
                        (n & 0xff) as u8,
                        255,
                    ))
                }
                8 => {
                    let n = u32::from_str_radix(hex, 16)
                        .map_err(|_| format!("invalid hex color '{s}'"))?;
                    Ok(Self::new(
                        ((n >> 24) & 0xff) as u8,
                        ((n >> 16) & 0xff) as u8,
                        ((n >> 8) & 0xff) as u8,
                        (n & 0xff) as u8,
                    ))
                }
                _ => Err(format!("invalid hex color length in '{s}'")),
            };
        }

        let lower = trimmed.to_ascii_lowercase();
        if let Some(inner) = lower.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
            let parts: Vec<&str> = inner.split(',').collect();
            if parts.len() != 3 {
                return Err(format!("rgb() expects 3 components in '{s}'"));
            }
            let r: u8 = parts[0]
                .trim()
                .parse()
                .map_err(|_| format!("invalid red channel in '{s}'"))?;
            let g: u8 = parts[1]
                .trim()
                .parse()
                .map_err(|_| format!("invalid green channel in '{s}'"))?;
            let b: u8 = parts[2]
                .trim()
                .parse()
                .map_err(|_| format!("invalid blue channel in '{s}'"))?;
            return Ok(Self::new(r, g, b, 255));
        }

        if let Some(inner) = lower
            .strip_prefix("rgba(")
            .and_then(|v| v.strip_suffix(')'))
        {
            let parts: Vec<&str> = inner.split(',').collect();
            if parts.len() != 4 {
                return Err(format!("rgba() expects 4 components in '{s}'"));
            }
            let r: u8 = parts[0]
                .trim()
                .parse()
                .map_err(|_| format!("invalid red channel in '{s}'"))?;
            let g: u8 = parts[1]
                .trim()
                .parse()
                .map_err(|_| format!("invalid green channel in '{s}'"))?;
            let b: u8 = parts[2]
                .trim()
                .parse()
                .map_err(|_| format!("invalid blue channel in '{s}'"))?;
            let a_f: f64 = parts[3]
                .trim()
                .parse()
                .map_err(|_| format!("invalid alpha channel in '{s}'"))?;
            if !a_f.is_finite() || !(0.0..=1.0).contains(&a_f) {
                return Err(format!("rgba() alpha must be in 0.0..=1.0 in '{s}'"));
            }
            return Ok(Self::new(r, g, b, (a_f * 255.0).round() as u8));
        }

        match lower.as_str() {
            "transparent" => Ok(Self::new(0, 0, 0, 0)),
            "black" => Ok(Self::new(0, 0, 0, 255)),
            "white" => Ok(Self::new(255, 255, 255, 255)),
            "red" => Ok(Self::new(255, 0, 0, 255)),
            "green" => Ok(Self::new(0, 128, 0, 255)),
            "blue" => Ok(Self::new(0, 0, 255, 255)),
            "yellow" => Ok(Self::new(255, 255, 0, 255)),
            "cyan" => Ok(Self::new(0, 255, 255, 255)),
            "magenta" => Ok(Self::new(255, 0, 255, 255)),
            "gray" | "grey" => Ok(Self::new(128, 128, 128, 255)),
            "orange" => Ok(Self::new(255, 165, 0, 255)),
            "purple" => Ok(Self::new(128, 0, 128, 255)),
            _ => Err(format!("unrecognized color '{s}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_spatial_units() {
        assert_eq!(Length::parse_str("120px").unwrap().resolve(1000.0), 120.0);
        assert_eq!(Length::parse_str("25%").unwrap().resolve(800.0), 200.0);
        assert_eq!(Length::parse_str("0.5norm").unwrap().resolve(1280.0), 640.0);
        assert_eq!(Length::parse_str("0.25n").unwrap().resolve(400.0), 100.0);
        assert_eq!(
            Length::parse_str("norm(0.75)").unwrap().resolve(400.0),
            300.0
        );
    }

    #[test]
    fn resolves_time_units() {
        assert_eq!(
            TimeValue::parse_str("2.5s").unwrap().resolve_seconds(30.0),
            2.5
        );
        assert_eq!(
            TimeValue::parse_str("500ms").unwrap().resolve_seconds(30.0),
            0.5
        );
        assert_eq!(
            TimeValue::parse_str("1.5m").unwrap().resolve_seconds(30.0),
            90.0
        );
        assert_eq!(
            TimeValue::parse_str("90f").unwrap().resolve_seconds(30.0),
            3.0
        );
    }

    #[test]
    fn parses_angles_and_colors() {
        assert!(
            (Angle::parse_str("180deg").unwrap().to_radians() - std::f64::consts::PI).abs() < 1e-9
        );
        assert!((Angle::parse_str("0.5turn").unwrap().to_degrees() - 180.0).abs() < 1e-9);
        assert_eq!(
            RgbaColor::parse("#2d8cff").unwrap(),
            RgbaColor::new(0x2d, 0x8c, 0xff, 255)
        );
        assert_eq!(
            RgbaColor::parse("#fff").unwrap(),
            RgbaColor::new(255, 255, 255, 255)
        );
        assert_eq!(
            RgbaColor::parse("rgba(10, 20, 30, 0.5)").unwrap(),
            RgbaColor::new(10, 20, 30, 128)
        );
    }
}
