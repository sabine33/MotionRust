use super::interpolate::{InterpolationMode, Keyframe};
use super::types::{PropertyId, PropertyValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatCount {
    #[default]
    Once,
    Finite(u32),
    Infinite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompositionMode {
    #[default]
    Replace,
    Add,
    Multiply,
}

impl CompositionMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "add" | "additive" => Self::Add,
            "multiply" | "mul" => Self::Multiply,
            _ => Self::Replace,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StaggerFrom {
    #[default]
    Start,
    End,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaggerSpec {
    pub each_seconds: f64,
    pub from: StaggerFrom,
}

impl StaggerSpec {
    pub fn delay_for(&self, index: usize, total: usize) -> f64 {
        if total <= 1 || self.each_seconds <= 0.0 {
            return 0.0;
        }
        let dist = match self.from {
            StaggerFrom::Start => index as f64,
            StaggerFrom::End => (total - 1 - index) as f64,
            StaggerFrom::Center => {
                let mid = (total - 1) as f64 / 2.0;
                (index as f64 - mid).abs()
            }
        };
        dist * self.each_seconds
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackConfig {
    pub delay_seconds: f64,
    pub duration_seconds: f64,
    pub repeat: RepeatCount,
    pub yoyo: bool,
    pub reverse: bool,
    pub composition: CompositionMode,
}

impl Default for PlaybackConfig {
    fn default() -> Self {
        Self {
            delay_seconds: 0.0,
            duration_seconds: 1.0,
            repeat: RepeatCount::Once,
            yoyo: false,
            reverse: false,
            composition: CompositionMode::Replace,
        }
    }
}

/// Deterministic animation event emitted during playback.
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationEventKind {
    OnStart,
    OnComplete,
    OnRepeat { iteration: u32 },
    Custom { name: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationEvent {
    pub time_seconds: f64,
    pub track_id: String,
    pub kind: AnimationEventKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimationCallback {
    pub event: AnimationEventKind,
    pub at_seconds: Option<f64>,
}

/// A single keyframed property animation track.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationTrack {
    pub id: String,
    pub property: PropertyId,
    pub keyframes: Vec<Keyframe<PropertyValue>>,
    pub playback: PlaybackConfig,
    pub expression: Option<String>,
    pub callbacks: Vec<AnimationCallback>,
}

impl AnimationTrack {
    pub fn cycle_duration(&self) -> f64 {
        let kf_span = self
            .keyframes
            .last()
            .map(|k| k.time_seconds)
            .unwrap_or(0.0)
            .max(0.0);
        if self.playback.duration_seconds > 0.0 {
            self.playback.duration_seconds
        } else {
            kf_span.max(1e-6)
        }
    }

    /// Maps an external timestamp `t` into `(local_time_seconds, is_active, iteration)`.
    pub fn map_time(&self, t: f64) -> (f64, bool, u32) {
        let d = self.cycle_duration();
        let start = self.playback.delay_seconds;
        if t < start {
            let initial = if self.playback.reverse { d } else { 0.0 };
            return (initial, false, 0);
        }
        let elapsed = t - start;
        let max_cycles: Option<u32> = match self.playback.repeat {
            RepeatCount::Once => Some(1),
            RepeatCount::Finite(n) => Some(n.max(1)),
            RepeatCount::Infinite => None,
        };

        let raw_iter = (elapsed / d).floor() as u32;
        if let Some(limit) = max_cycles {
            if elapsed >= d * limit as f64 {
                let last_iter = limit - 1;
                let reversed = self.playback.reverse ^ (self.playback.yoyo && last_iter % 2 == 1);
                let final_local = if reversed { 0.0 } else { d };
                return (final_local, false, last_iter);
            }
        }

        let iter = raw_iter;
        let mut local = elapsed - (iter as f64) * d;
        let reversed = self.playback.reverse ^ (self.playback.yoyo && iter % 2 == 1);
        if reversed {
            local = d - local;
        }
        (local.clamp(0.0, d), true, iter)
    }

    /// Total active span if finite, or `None` if infinite.
    pub fn total_end_seconds(&self) -> Option<f64> {
        let d = self.cycle_duration();
        match self.playback.repeat {
            RepeatCount::Once => Some(self.playback.delay_seconds + d),
            RepeatCount::Finite(n) => Some(self.playback.delay_seconds + d * (n.max(1) as f64)),
            RepeatCount::Infinite => None,
        }
    }
}

/// Composable animation tree supporting parallel, sequential, and staggered execution.
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationNode {
    Single(AnimationTrack),
    Parallel {
        delay_seconds: f64,
        stagger: Option<StaggerSpec>,
        children: Vec<AnimationNode>,
    },
    Sequence {
        delay_seconds: f64,
        gap_seconds: f64,
        children: Vec<AnimationNode>,
    },
}

impl AnimationNode {
    /// Flattens into deterministic `AnimationTrack`s with resolved start delays.
    pub fn flatten(&self, base_delay: f64) -> Vec<AnimationTrack> {
        match self {
            AnimationNode::Single(track) => {
                let mut t = track.clone();
                t.playback.delay_seconds += base_delay;
                vec![t]
            }
            AnimationNode::Parallel {
                delay_seconds,
                stagger,
                children,
            } => {
                let total = children.len();
                let mut out = Vec::new();
                for (i, child) in children.iter().enumerate() {
                    let s_delay = stagger.map(|s| s.delay_for(i, total)).unwrap_or(0.0);
                    out.extend(child.flatten(base_delay + delay_seconds + s_delay));
                }
                out
            }
            AnimationNode::Sequence {
                delay_seconds,
                gap_seconds,
                children,
            } => {
                let mut cursor = base_delay + delay_seconds;
                let mut out = Vec::new();
                for child in children {
                    let flattened = child.flatten(cursor);
                    let max_end = flattened
                        .iter()
                        .filter_map(|t| t.total_end_seconds())
                        .fold(cursor, f64::max);
                    out.extend(flattened);
                    cursor = max_end + gap_seconds;
                }
                out
            }
        }
    }
}

/// Links a target property on the current object to a source object/property.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertyLink {
    pub source_object: String,
    pub source_property: PropertyId,
    pub target_property: PropertyId,
    pub scale: f64,
    pub offset: f64,
    pub expression: Option<String>,
}

/// Deterministic post-evaluation constraint on a property.
#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    Clamp {
        property: PropertyId,
        min: f64,
        max: f64,
    },
    LockAxis {
        property: PropertyId,
        value: f64,
    },
    MaintainDistance {
        target_position: [f64; 3],
        distance: f64,
    },
    LookAt {
        target_position: [f64; 2],
    },
}

/// Built-in animation preset definitions.
#[derive(Debug, Clone, PartialEq)]
pub enum AnimationPreset {
    FadeIn,
    FadeOut,
    SlideInLeft { distance: f64 },
    SlideInRight { distance: f64 },
    SlideInUp { distance: f64 },
    SlideInDown { distance: f64 },
    PopIn,
    Pulse { scale_peak: f64 },
    Spin { degrees: f64 },
    BounceIn,
    Shake { amplitude: f64 },
}

impl AnimationPreset {
    pub fn parse(name: &str, distance_or_amount: Option<f64>) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "fade-in" | "fade_in" => Some(Self::FadeIn),
            "fade-out" | "fade_out" => Some(Self::FadeOut),
            "slide-in-left" | "slide_in_left" => Some(Self::SlideInLeft {
                distance: distance_or_amount.unwrap_or(120.0),
            }),
            "slide-in-right" | "slide_in_right" => Some(Self::SlideInRight {
                distance: distance_or_amount.unwrap_or(120.0),
            }),
            "slide-in-up" | "slide_in_up" => Some(Self::SlideInUp {
                distance: distance_or_amount.unwrap_or(120.0),
            }),
            "slide-in-down" | "slide_in_down" => Some(Self::SlideInDown {
                distance: distance_or_amount.unwrap_or(120.0),
            }),
            "pop-in" | "pop_in" => Some(Self::PopIn),
            "pulse" => Some(Self::Pulse {
                scale_peak: distance_or_amount.unwrap_or(1.15),
            }),
            "spin" => Some(Self::Spin {
                degrees: distance_or_amount.unwrap_or(360.0),
            }),
            "bounce-in" | "bounce_in" => Some(Self::BounceIn),
            "shake" => Some(Self::Shake {
                amplitude: distance_or_amount.unwrap_or(16.0),
            }),
            _ => None,
        }
    }

    pub fn expand(
        &self,
        id_prefix: &str,
        base_pos: [f64; 2],
        playback: PlaybackConfig,
    ) -> Vec<AnimationTrack> {
        let d = playback.duration_seconds.max(1e-6);
        let mk = |suffix: &str,
                  prop: PropertyId,
                  kfs: Vec<Keyframe<PropertyValue>>,
                  pb: PlaybackConfig| {
            AnimationTrack {
                id: format!("{id_prefix}::{suffix}"),
                property: prop,
                keyframes: kfs,
                playback: pb,
                expression: None,
                callbacks: Vec::new(),
            }
        };
        match *self {
            Self::FadeIn => vec![mk(
                "opacity",
                PropertyId::Opacity,
                vec![
                    Keyframe::new(0.0, PropertyValue::Scalar(0.0), InterpolationMode::EaseOut),
                    Keyframe::new(d, PropertyValue::Scalar(1.0), InterpolationMode::Linear),
                ],
                playback,
            )],
            Self::FadeOut => vec![mk(
                "opacity",
                PropertyId::Opacity,
                vec![
                    Keyframe::new(0.0, PropertyValue::Scalar(1.0), InterpolationMode::EaseIn),
                    Keyframe::new(d, PropertyValue::Scalar(0.0), InterpolationMode::Linear),
                ],
                playback,
            )],
            Self::SlideInLeft { distance } => vec![mk(
                "x",
                PropertyId::PositionX,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(base_pos[0] - distance),
                        InterpolationMode::EaseOutCubic,
                    ),
                    Keyframe::new(
                        d,
                        PropertyValue::Scalar(base_pos[0]),
                        InterpolationMode::Linear,
                    ),
                ],
                playback,
            )],
            Self::SlideInRight { distance } => vec![mk(
                "x",
                PropertyId::PositionX,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(base_pos[0] + distance),
                        InterpolationMode::EaseOutCubic,
                    ),
                    Keyframe::new(
                        d,
                        PropertyValue::Scalar(base_pos[0]),
                        InterpolationMode::Linear,
                    ),
                ],
                playback,
            )],
            Self::SlideInUp { distance } => vec![mk(
                "y",
                PropertyId::PositionY,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(base_pos[1] + distance),
                        InterpolationMode::EaseOutCubic,
                    ),
                    Keyframe::new(
                        d,
                        PropertyValue::Scalar(base_pos[1]),
                        InterpolationMode::Linear,
                    ),
                ],
                playback,
            )],
            Self::SlideInDown { distance } => vec![mk(
                "y",
                PropertyId::PositionY,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(base_pos[1] - distance),
                        InterpolationMode::EaseOutCubic,
                    ),
                    Keyframe::new(
                        d,
                        PropertyValue::Scalar(base_pos[1]),
                        InterpolationMode::Linear,
                    ),
                ],
                playback,
            )],
            Self::PopIn => vec![
                mk(
                    "scale",
                    PropertyId::Scale,
                    vec![
                        Keyframe::new(
                            0.0,
                            PropertyValue::Scalar(0.0),
                            InterpolationMode::Spring(Default::default()),
                        ),
                        Keyframe::new(d, PropertyValue::Scalar(1.0), InterpolationMode::Linear),
                    ],
                    playback.clone(),
                ),
                mk(
                    "opacity",
                    PropertyId::Opacity,
                    vec![
                        Keyframe::new(0.0, PropertyValue::Scalar(0.0), InterpolationMode::EaseOut),
                        Keyframe::new(
                            d * 0.4,
                            PropertyValue::Scalar(1.0),
                            InterpolationMode::Linear,
                        ),
                    ],
                    playback,
                ),
            ],
            Self::Pulse { scale_peak } => vec![mk(
                "scale",
                PropertyId::Scale,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(1.0),
                        InterpolationMode::EaseInOut,
                    ),
                    Keyframe::new(
                        d * 0.5,
                        PropertyValue::Scalar(scale_peak),
                        InterpolationMode::EaseInOut,
                    ),
                    Keyframe::new(d, PropertyValue::Scalar(1.0), InterpolationMode::Linear),
                ],
                playback,
            )],
            Self::Spin { degrees } => vec![mk(
                "rotation",
                PropertyId::RotationZ,
                vec![
                    Keyframe::new(0.0, PropertyValue::Scalar(0.0), InterpolationMode::Linear),
                    Keyframe::new(d, PropertyValue::Scalar(degrees), InterpolationMode::Linear),
                ],
                playback,
            )],
            Self::BounceIn => vec![mk(
                "scale",
                PropertyId::Scale,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(0.0),
                        InterpolationMode::Spring(super::interpolate::SpringParams {
                            stiffness: 240.0,
                            damping: 12.0,
                            mass: 1.0,
                            initial_velocity: 0.0,
                        }),
                    ),
                    Keyframe::new(d, PropertyValue::Scalar(1.0), InterpolationMode::Linear),
                ],
                playback,
            )],
            Self::Shake { amplitude } => vec![mk(
                "x",
                PropertyId::PositionX,
                vec![
                    Keyframe::new(
                        0.0,
                        PropertyValue::Scalar(base_pos[0]),
                        InterpolationMode::DampedOscillation(
                            super::interpolate::DampedOscillationParams {
                                amplitude,
                                frequency_hz: 8.0,
                                decay: 5.0,
                                phase_rad: 0.0,
                            },
                        ),
                    ),
                    Keyframe::new(
                        d,
                        PropertyValue::Scalar(base_pos[0]),
                        InterpolationMode::Linear,
                    ),
                ],
                playback,
            )],
        }
    }
}
