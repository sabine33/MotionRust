use std::fmt;

const FRAME_EPS: f64 = 1e-9;

/// Exact rational frame rate / timebase (frames per second = `numerator / denominator`).
///
/// Common examples:
/// - `24/1` (24 fps film)
/// - `25/1` (25 fps PAL)
/// - `30/1` (30 fps)
/// - `60/1` (60 fps)
/// - `24000/1001` (23.976 fps NTSC film)
/// - `30000/1001` (29.97 fps NTSC)
/// - `60000/1001` (59.94 fps NTSC)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Timebase {
    pub numerator: u64,
    pub denominator: u64,
}

impl Default for Timebase {
    fn default() -> Self {
        Self::fps_30()
    }
}

impl Timebase {
    pub fn new(numerator: u64, denominator: u64) -> Result<Self, String> {
        if numerator == 0 || denominator == 0 {
            return Err(format!(
                "invalid timebase {numerator}/{denominator}: numerator and denominator must be > 0"
            ));
        }
        let g = gcd(numerator, denominator);
        Ok(Self {
            numerator: numerator / g,
            denominator: denominator / g,
        })
    }

    pub const fn fps_24() -> Self {
        Self {
            numerator: 24,
            denominator: 1,
        }
    }

    pub const fn fps_25() -> Self {
        Self {
            numerator: 25,
            denominator: 1,
        }
    }

    pub const fn fps_30() -> Self {
        Self {
            numerator: 30,
            denominator: 1,
        }
    }

    pub const fn fps_60() -> Self {
        Self {
            numerator: 60,
            denominator: 1,
        }
    }

    pub const fn ntsc_23_976() -> Self {
        Self {
            numerator: 24000,
            denominator: 1001,
        }
    }

    pub const fn ntsc_29_97() -> Self {
        Self {
            numerator: 30000,
            denominator: 1001,
        }
    }

    pub const fn ntsc_59_94() -> Self {
        Self {
            numerator: 60000,
            denominator: 1001,
        }
    }

    /// Construct a `Timebase` from a floating-point FPS value, recognizing standard NTSC drop rates.
    pub fn from_fps(fps: f64) -> Result<Self, String> {
        if !fps.is_finite() || fps <= 0.0 {
            return Err(format!("fps ({fps}) must be a positive finite number"));
        }
        // Recognize well-known NTSC fractional rates accurately
        if (fps - 24000.0 / 1001.0).abs() < 0.001 {
            return Ok(Self::ntsc_23_976());
        }
        if (fps - 30000.0 / 1001.0).abs() < 0.001 {
            return Ok(Self::ntsc_29_97());
        }
        if (fps - 60000.0 / 1001.0).abs() < 0.001 {
            return Ok(Self::ntsc_59_94());
        }
        let rounded = fps.round();
        if (fps - rounded).abs() < 1e-9 && rounded >= 1.0 && rounded <= u64::MAX as f64 {
            return Self::new(rounded as u64, 1);
        }
        // Rational approximation scaled by 1000
        let scale = 1_000_000.0;
        let num = (fps * scale).round() as u64;
        let den = scale as u64;
        Self::new(num, den)
    }

    /// Parse a timebase string such as `"30"`, `"60"`, `"30000/1001"`, `"29.97"`, `"23.976fps"`, `"ntsc"`.
    pub fn parse_str(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err("empty timebase value".to_string());
        }
        let cleaned = trimmed
            .strip_suffix("fps")
            .or_else(|| trimmed.strip_suffix("FPS"))
            .unwrap_or(trimmed)
            .trim();

        match cleaned.to_ascii_lowercase().as_str() {
            "ntsc" | "29.97" => return Ok(Self::ntsc_29_97()),
            "ntsc-film" | "ntsc_film" | "23.976" => return Ok(Self::ntsc_23_976()),
            "ntsc-hd" | "ntsc_hd" | "59.94" => return Ok(Self::ntsc_59_94()),
            "film" => return Ok(Self::fps_24()),
            "pal" => return Ok(Self::fps_25()),
            _ => {}
        }

        if let Some((num_s, den_s)) = cleaned.split_once('/') {
            let num: u64 = num_s
                .trim()
                .parse()
                .map_err(|_| format!("invalid timebase numerator in '{s}'"))?;
            let den: u64 = den_s
                .trim()
                .parse()
                .map_err(|_| format!("invalid timebase denominator in '{s}'"))?;
            return Self::new(num, den);
        }

        let fps: f64 = cleaned
            .parse()
            .map_err(|_| format!("invalid timebase '{s}'; expected e.g. 30, 60, or 30000/1001"))?;
        Self::from_fps(fps)
    }

    /// Effective frames per second as `f64`.
    pub fn fps(&self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }

    /// Duration of one frame in seconds.
    pub fn frame_duration_seconds(&self) -> f64 {
        self.denominator as f64 / self.numerator as f64
    }

    /// Exact timestamp (in seconds) of the start of `frame`.
    pub fn frame_to_seconds(&self, frame: i64) -> f64 {
        (frame as f64 * self.denominator as f64) / self.numerator as f64
    }

    /// Floor frame index containing `seconds`, with tiny epsilon tolerance so exact
    /// frame boundaries (e.g. `3.0 / 30.0 * 30.0 = 2.9999999999999996`) resolve to frame `3`.
    pub fn seconds_to_frame_floor(&self, seconds: f64) -> i64 {
        let exact = seconds * self.fps();
        (exact + FRAME_EPS).floor() as i64
    }

    /// Ceil frame index at or after `seconds`, with tiny epsilon tolerance.
    pub fn seconds_to_frame_ceil(&self, seconds: f64) -> i64 {
        let exact = seconds * self.fps();
        (exact - FRAME_EPS).ceil() as i64
    }

    /// Nearest frame index to `seconds`.
    pub fn seconds_to_frame_round(&self, seconds: f64) -> i64 {
        (seconds * self.fps()).round() as i64
    }

    /// Snap a timestamp in seconds to the start of the frame containing it.
    pub fn snap_to_frame_floor(&self, seconds: f64) -> f64 {
        self.frame_to_seconds(self.seconds_to_frame_floor(seconds))
    }

    /// Snap a timestamp in seconds to the nearest frame boundary.
    pub fn snap_to_frame_round(&self, seconds: f64) -> f64 {
        self.frame_to_seconds(self.seconds_to_frame_round(seconds))
    }

    /// Number of discrete frames covering `[0, duration_seconds)`.
    pub fn total_frames(&self, duration_seconds: f64) -> u64 {
        if duration_seconds <= 0.0 {
            return 0;
        }
        self.seconds_to_frame_ceil(duration_seconds).max(0) as u64
    }

    /// Half-open frame index range `[start_frame, end_frame)` for a time interval `[start, end)`.
    pub fn frame_range_for_seconds(&self, start_seconds: f64, end_seconds: f64) -> (i64, i64) {
        let start = self.seconds_to_frame_floor(start_seconds);
        let end = self.seconds_to_frame_ceil(end_seconds).max(start);
        (start, end)
    }

    /// Convert a frame index from `self` timebase into `target` timebase using exact integer math.
    pub fn convert_frame(&self, frame: i64, target: &Timebase) -> i64 {
        if self == target {
            return frame;
        }
        let num = (frame as i128) * (self.denominator as i128) * (target.numerator as i128);
        let den = (self.numerator as i128) * (target.denominator as i128);
        if den == 0 {
            return 0;
        }
        num.div_euclid(den) as i64
    }

    /// Convert a timestamp in seconds to the frame-snapped timestamp in `target` timebase.
    pub fn convert_time_snapped(&self, seconds: f64, target: &Timebase) -> f64 {
        let target_frame = target.seconds_to_frame_floor(seconds);
        target.frame_to_seconds(target_frame)
    }

    /// Returns true if `seconds` lies on a frame boundary of this timebase (within epsilon).
    pub fn is_on_frame_boundary(&self, seconds: f64) -> bool {
        let exact = seconds * self.fps();
        (exact - exact.round()).abs() <= 1e-6
    }

    /// Format a timestamp as `HH:MM:SS:FF` timecode.
    pub fn format_timecode(&self, frame: i64) -> String {
        let nominal = self.fps().round().max(1.0) as i64;
        let abs_f = frame.unsigned_abs() as i64;
        let ff = abs_f % nominal;
        let total_sec = abs_f / nominal;
        let ss = total_sec % 60;
        let mm = (total_sec / 60) % 60;
        let hh = total_sec / 3600;
        if frame < 0 {
            format!("-{hh:02}:{mm:02}:{ss:02}:{ff:02}")
        } else {
            format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}")
        }
    }
}

impl fmt::Display for Timebase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.denominator == 1 {
            write!(f, "{}fps", self.numerator)
        } else {
            write!(
                f,
                "{}/{} ({:.3}fps)",
                self.numerator,
                self.denominator,
                self.fps()
            )
        }
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}
