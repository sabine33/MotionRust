use std::collections::BTreeMap;

use crate::lang::ir::BlendMode;
use crate::lang::units::RgbaColor;

use super::timebase::Timebase;

const TIME_EPS: f64 = 1e-9;

/// Half-open or closed time interval `[start_seconds, end_seconds]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeRange {
    pub start_seconds: f64,
    pub end_seconds: f64,
}

impl TimeRange {
    pub fn new(start_seconds: f64, end_seconds: f64) -> Result<Self, String> {
        if !start_seconds.is_finite() || !end_seconds.is_finite() {
            return Err("time range bounds must be finite".to_string());
        }
        if start_seconds < 0.0 {
            return Err(format!("time range start ({start_seconds}) must be >= 0"));
        }
        if end_seconds < start_seconds {
            return Err(format!(
                "time range end ({end_seconds}) must be >= start ({start_seconds})"
            ));
        }
        Ok(Self {
            start_seconds,
            end_seconds,
        })
    }

    pub fn duration_seconds(&self) -> f64 {
        (self.end_seconds - self.start_seconds).max(0.0)
    }

    /// Returns true if `time` is inside `[start_seconds, end_seconds)`.
    pub fn contains_half_open(&self, time: f64) -> bool {
        time + TIME_EPS >= self.start_seconds && time < self.end_seconds - TIME_EPS
    }

    /// Returns true if `time` is inside `[start_seconds, end_seconds]`.
    pub fn contains_inclusive(&self, time: f64) -> bool {
        time + TIME_EPS >= self.start_seconds && time <= self.end_seconds + TIME_EPS
    }

    /// Convert to half-open frame range `[start_frame, end_frame)` in the given timebase.
    pub fn to_frame_range(&self, timebase: &Timebase) -> (i64, i64) {
        timebase.frame_range_for_seconds(self.start_seconds, self.end_seconds)
    }
}

/// Looping behavior when playback moves beyond a clip's or timeline's cycle duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoopMode {
    #[default]
    None,
    /// Restart from 0 when reaching the end of the cycle.
    Loop,
    /// Bounce forward then backward continuously.
    PingPong,
    /// Clamp to the last frame / start frame when exceeding bounds.
    Hold,
}

impl LoopMode {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "false" | "once" => Ok(LoopMode::None),
            "loop" | "repeat" | "true" | "cycle" => Ok(LoopMode::Loop),
            "ping_pong" | "ping-pong" | "pingpong" | "bounce" | "mirror" => Ok(LoopMode::PingPong),
            "hold" | "clamp" | "freeze" => Ok(LoopMode::Hold),
            other => Err(format!(
                "unsupported loop mode '{other}'; expected none, loop, ping_pong, or hold"
            )),
        }
    }
}

/// What a clip plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipSource {
    /// A compiled composition (may itself contain layers and/or a nested timeline).
    Composition { id: String },
    /// Another independent timeline (nested timeline composition).
    Timeline { id: String },
    /// A specific layer inside a composition.
    Layer {
        composition_id: String,
        layer_id: String,
    },
    /// A declared project asset (image, video, audio, etc.).
    Asset { id: String },
    /// A solid color fill clip.
    Solid { color: RgbaColor },
}

impl ClipSource {
    pub fn is_compatible_for_join(&self, other: &ClipSource) -> bool {
        self == other
    }
}

/// Easing function for time remapping curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RemapEasing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Smoothstep,
    /// Step/hold previous keyframe's source time until the next keyframe.
    Hold,
}

impl RemapEasing {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "linear" => Ok(RemapEasing::Linear),
            "ease-in" | "ease_in" | "easein" => Ok(RemapEasing::EaseIn),
            "ease-out" | "ease_out" | "easeout" => Ok(RemapEasing::EaseOut),
            "ease-in-out" | "ease_in_out" | "easeinout" => Ok(RemapEasing::EaseInOut),
            "smoothstep" => Ok(RemapEasing::Smoothstep),
            "hold" | "step" | "constant" => Ok(RemapEasing::Hold),
            other => Err(format!(
                "unsupported time_remap easing '{other}'; expected linear, ease-in, ease-out, ease-in-out, smoothstep, or hold"
            )),
        }
    }

    pub fn apply(self, t: f64) -> f64 {
        let u = t.clamp(0.0, 1.0);
        match self {
            RemapEasing::Linear => u,
            RemapEasing::EaseIn => u * u,
            RemapEasing::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
            RemapEasing::EaseInOut => {
                if u < 0.5 {
                    2.0 * u * u
                } else {
                    1.0 - (-2.0 * u + 2.0).powi(2) / 2.0
                }
            }
            RemapEasing::Smoothstep => u * u * (3.0 - 2.0 * u),
            RemapEasing::Hold => 0.0,
        }
    }
}

/// A single point on a clip's time-remapping curve.
///
/// Maps clip-local elapsed time `at_seconds` to `source_time_seconds` inside the clip source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeRemapKeyframe {
    pub at_seconds: f64,
    pub source_time_seconds: f64,
    pub easing: RemapEasing,
}

/// A freeze-frame interval within a clip's playback.
///
/// During `[at_seconds, at_seconds + duration_seconds)` in clip-local elapsed time,
/// the clip holds `source_time_seconds` (or the source time at `at_seconds` if `None`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreezeRange {
    pub at_seconds: f64,
    pub duration_seconds: f64,
    pub source_time_seconds: Option<f64>,
}

/// A point or range marker attached to a timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledMarker {
    pub id: String,
    pub name: String,
    pub time_seconds: f64,
    pub duration_seconds: f64,
    pub color: Option<RgbaColor>,
    pub metadata: BTreeMap<String, String>,
}

impl CompiledMarker {
    pub fn end_seconds(&self) -> f64 {
        self.time_seconds + self.duration_seconds.max(0.0)
    }

    pub fn is_range(&self) -> bool {
        self.duration_seconds > TIME_EPS
    }
}

/// A named event fired at a specific timestamp on a timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTimelineEvent {
    pub id: String,
    pub name: String,
    pub time_seconds: f64,
    pub payload: BTreeMap<String, serde_yaml::Value>,
}

/// A compiled clip placed on a track.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledClip {
    pub id: String,
    pub name: String,
    pub source: ClipSource,
    /// Timeline start timestamp (seconds).
    pub start_seconds: f64,
    /// Duration on the timeline (seconds).
    pub duration_seconds: f64,
    /// Source in-point offset (seconds).
    pub offset_seconds: f64,
    /// Optional explicit source out-point (seconds).
    pub source_out_seconds: Option<f64>,
    /// Natural duration of the referenced source (seconds), if known.
    pub source_duration_seconds: Option<f64>,
    /// Trim removed from the head (informational/preserved for editing).
    pub trim_start_seconds: f64,
    /// Trim removed from the tail (informational/preserved for editing).
    pub trim_end_seconds: f64,
    /// Draw order within the track (higher draws on top).
    pub order: i32,
    /// Original declaration index for deterministic tie-breaking.
    pub declaration_index: usize,
    pub visible: bool,
    pub opacity: f32,
    pub blend_mode: Option<BlendMode>,
    /// Playback speed / time scale multiplier (`1.0` = normal, `2.0` = 2x faster, `0.5` = half speed).
    /// Negative values also flip playback direction.
    pub speed: f64,
    /// Play the clip's source window in reverse.
    pub reverse: bool,
    /// Looping mode when local source time exceeds source duration.
    pub loop_mode: LoopMode,
    /// Optional maximum number of loops (`None` = unlimited within clip duration).
    pub loop_count: Option<u32>,
    /// If set, freezes the clip at this exact source timestamp for its entire duration.
    pub freeze_frame_seconds: Option<f64>,
    /// Optional freeze intervals inside the clip's elapsed time.
    pub freeze_ranges: Vec<FreezeRange>,
    /// Keyframed time remapping curve (sorted ascending by `at_seconds`).
    pub time_remap: Vec<TimeRemapKeyframe>,
}

impl CompiledClip {
    /// Timeline end timestamp (seconds).
    pub fn end_seconds(&self) -> f64 {
        self.start_seconds + self.duration_seconds
    }

    /// Returns true if `time_seconds` falls within `[start, end)`.
    pub fn is_active_at(&self, time_seconds: f64) -> bool {
        time_seconds + TIME_EPS >= self.start_seconds
            && time_seconds < self.end_seconds() - TIME_EPS
    }

    /// Returns true if this clip overlaps `other` in timeline time.
    pub fn overlaps(&self, other: &CompiledClip) -> bool {
        self.start_seconds < other.end_seconds() - TIME_EPS
            && other.start_seconds < self.end_seconds() - TIME_EPS
    }

    /// Effective positive speed magnitude.
    pub fn speed_magnitude(&self) -> f64 {
        self.speed.abs().max(f64::EPSILON)
    }

    /// Effective reverse flag taking both `reverse` and sign of `speed` into account.
    pub fn is_effectively_reversed(&self) -> bool {
        if self.speed < 0.0 {
            !self.reverse
        } else {
            self.reverse
        }
    }

    /// Effective cycle duration of the underlying source window, if bounded.
    pub fn source_cycle_duration(&self) -> Option<f64> {
        if let Some(src_out) = self.source_out_seconds {
            let w = src_out - self.offset_seconds;
            if w > TIME_EPS {
                return Some(w);
            }
        }
        if let Some(src_dur) = self.source_duration_seconds {
            if src_dur > TIME_EPS {
                return Some(src_dur);
            }
        }
        let spanned = self.duration_seconds * self.speed_magnitude();
        if spanned > TIME_EPS {
            Some(spanned)
        } else {
            None
        }
    }

    /// Frame range `[start_frame, end_frame)` in the given timebase.
    pub fn frame_range(&self, timebase: &Timebase) -> (i64, i64) {
        timebase.frame_range_for_seconds(self.start_seconds, self.end_seconds())
    }
}

/// A compiled track containing zero or more (possibly overlapping) clips.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTrack {
    pub id: String,
    pub name: String,
    pub order: i32,
    pub declaration_index: usize,
    pub visible: bool,
    pub muted: bool,
    pub locked: bool,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    /// Optional layer id hint when binding track output to a composition layer.
    pub layer_id: Option<String>,
    pub clips: Vec<CompiledClip>,
}

impl CompiledTrack {
    pub fn clip(&self, id: &str) -> Option<&CompiledClip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn clip_mut(&mut self, id: &str) -> Option<&mut CompiledClip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    /// Returns all overlapping clip pairs `(id_a, id_b)` on this track.
    pub fn overlapping_pairs(&self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        for i in 0..self.clips.len() {
            for j in (i + 1)..self.clips.len() {
                if self.clips[i].overlaps(&self.clips[j]) {
                    pairs.push((self.clips[i].id.clone(), self.clips[j].id.clone()));
                }
            }
        }
        pairs
    }
}

/// A complete compiled timeline with independent timebase, tracks, clips, markers, events, and ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTimeline {
    pub id: String,
    pub name: String,
    pub timebase: Timebase,
    pub duration_seconds: f64,
    pub range: TimeRange,
    pub work_area: TimeRange,
    pub loop_mode: LoopMode,
    pub reverse: bool,
    pub background: Option<RgbaColor>,
    /// Tracks stably sorted ascending by `(order, declaration_index)`.
    pub tracks: Vec<CompiledTrack>,
    pub markers: Vec<CompiledMarker>,
    pub events: Vec<CompiledTimelineEvent>,
}

impl CompiledTimeline {
    pub fn fps(&self) -> f64 {
        self.timebase.fps()
    }

    pub fn total_frames(&self) -> u64 {
        self.timebase.total_frames(self.duration_seconds)
    }

    pub fn work_area_frame_range(&self) -> (i64, i64) {
        self.work_area.to_frame_range(&self.timebase)
    }

    pub fn track(&self, id: &str) -> Option<&CompiledTrack> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: &str) -> Option<&mut CompiledTrack> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub fn find_clip(&self, clip_id: &str) -> Option<(&CompiledTrack, &CompiledClip)> {
        for track in &self.tracks {
            if let Some(clip) = track.clip(clip_id) {
                return Some((track, clip));
            }
        }
        None
    }

    /// Sort tracks stably ascending by `(order, declaration_index)`.
    pub fn sort_tracks(&mut self) {
        self.tracks.sort_by_key(|t| (t.order, t.declaration_index));
    }

    /// Reorder a track by assigning it a new `order` value and re-sorting tracks.
    pub fn reorder_track(&mut self, track_id: &str, new_order: i32) -> Result<(), String> {
        let track = self
            .track_mut(track_id)
            .ok_or_else(|| format!("track '{track_id}' not found"))?;
        track.order = new_order;
        self.sort_tracks();
        Ok(())
    }

    /// Update the active range of the timeline.
    pub fn set_range(&mut self, start_seconds: f64, end_seconds: f64) -> Result<(), String> {
        self.range = TimeRange::new(start_seconds, end_seconds)?;
        Ok(())
    }

    /// Update the work area of the timeline.
    pub fn set_work_area(&mut self, start_seconds: f64, end_seconds: f64) -> Result<(), String> {
        self.work_area = TimeRange::new(start_seconds, end_seconds)?;
        Ok(())
    }

    /// Trim a clip's timeline start/end window.
    ///
    /// When the head (`new_start`) moves forward/backward, `offset_seconds` shifts by
    /// `delta * speed_magnitude` (when not reversed) so the clip remains synchronized to source time.
    pub fn trim_clip(
        &mut self,
        track_id: &str,
        clip_id: &str,
        new_start_seconds: f64,
        new_end_seconds: f64,
    ) -> Result<(), String> {
        if !new_start_seconds.is_finite() || !new_end_seconds.is_finite() {
            return Err("trim bounds must be finite".to_string());
        }
        if new_start_seconds < 0.0 {
            return Err("trim start must be >= 0".to_string());
        }
        if new_end_seconds <= new_start_seconds {
            return Err("trim end must be > trim start".to_string());
        }

        let track = self
            .track_mut(track_id)
            .ok_or_else(|| format!("track '{track_id}' not found"))?;
        let clip = track
            .clip_mut(clip_id)
            .ok_or_else(|| format!("clip '{clip_id}' not found in track '{track_id}'"))?;

        let old_start = clip.start_seconds;
        let old_end = clip.end_seconds();
        let speed = clip.speed_magnitude();
        let head_delta = new_start_seconds - old_start;
        let tail_delta = old_end - new_end_seconds;

        if !clip.is_effectively_reversed() {
            let new_offset = clip.offset_seconds + head_delta * speed;
            if new_offset < -TIME_EPS {
                return Err(format!(
                    "cannot trim clip '{clip_id}' head before source start (offset would be {new_offset:.4}s)"
                ));
            }
            clip.offset_seconds = new_offset.max(0.0);
        } else {
            // In reverse playback, trimming the tail moves the end of the source window (offset).
            let new_offset = clip.offset_seconds + tail_delta * speed;
            if new_offset < -TIME_EPS {
                return Err(format!(
                    "cannot trim clip '{clip_id}' tail before source start (offset would be {new_offset:.4}s)"
                ));
            }
            clip.offset_seconds = new_offset.max(0.0);
        }

        clip.trim_start_seconds = (clip.trim_start_seconds + head_delta).max(0.0);
        clip.trim_end_seconds = (clip.trim_end_seconds + tail_delta).max(0.0);
        clip.start_seconds = new_start_seconds;
        clip.duration_seconds = new_end_seconds - new_start_seconds;
        Ok(())
    }

    /// Split a clip in place at `split_time_seconds`, replacing it with `(left_id, right_id)`.
    pub fn split_clip(
        &mut self,
        track_id: &str,
        clip_id: &str,
        split_time_seconds: f64,
        left_id: &str,
        right_id: &str,
    ) -> Result<(CompiledClip, CompiledClip), String> {
        let track = self
            .track_mut(track_id)
            .ok_or_else(|| format!("track '{track_id}' not found"))?;
        let idx = track
            .clips
            .iter()
            .position(|c| c.id == clip_id)
            .ok_or_else(|| format!("clip '{clip_id}' not found in track '{track_id}'"))?;

        let clip = &track.clips[idx];
        let start = clip.start_seconds;
        let end = clip.end_seconds();
        if !split_time_seconds.is_finite()
            || split_time_seconds <= start + TIME_EPS
            || split_time_seconds >= end - TIME_EPS
        {
            return Err(format!(
                "split time {split_time_seconds:.4}s must lie strictly inside clip '{clip_id}' [{start:.4}s, {end:.4}s]"
            ));
        }

        let left_dur = split_time_seconds - start;
        let right_dur = end - split_time_seconds;
        let speed = clip.speed_magnitude();

        let mut left = clip.clone();
        left.id = left_id.to_string();
        left.duration_seconds = left_dur;

        let mut right = clip.clone();
        right.id = right_id.to_string();
        right.start_seconds = split_time_seconds;
        right.duration_seconds = right_dur;
        right.declaration_index = clip.declaration_index + 1;

        if !clip.is_effectively_reversed() {
            right.offset_seconds = clip.offset_seconds + left_dur * speed;
            left.source_out_seconds = Some(left.offset_seconds + left_dur * speed);
            right.source_out_seconds = clip
                .source_out_seconds
                .or(Some(clip.offset_seconds + clip.duration_seconds * speed));
        } else {
            // In reverse, left half plays the later source slice and right half plays the earlier slice.
            left.offset_seconds = clip.offset_seconds + right_dur * speed;
            right.offset_seconds = clip.offset_seconds;
            left.source_out_seconds = Some(left.offset_seconds + left_dur * speed);
            right.source_out_seconds = Some(right.offset_seconds + right_dur * speed);
        }

        // Partition any time_remap keyframes relative to each half's local elapsed time.
        if !clip.time_remap.is_empty() {
            left.time_remap = clip
                .time_remap
                .iter()
                .filter(|k| k.at_seconds <= left_dur + TIME_EPS)
                .copied()
                .collect();
            right.time_remap = clip
                .time_remap
                .iter()
                .filter(|k| k.at_seconds >= left_dur - TIME_EPS)
                .map(|k| TimeRemapKeyframe {
                    at_seconds: (k.at_seconds - left_dur).max(0.0),
                    source_time_seconds: k.source_time_seconds,
                    easing: k.easing,
                })
                .collect();
        }

        track.clips.splice(idx..=idx, [left.clone(), right.clone()]);
        Ok((left, right))
    }

    /// Join two adjacent compatible clips on the same track into a single clip.
    pub fn join_clips(
        &mut self,
        track_id: &str,
        first_clip_id: &str,
        second_clip_id: &str,
        joined_id: &str,
    ) -> Result<CompiledClip, String> {
        if first_clip_id == second_clip_id {
            return Err("cannot join a clip with itself".to_string());
        }
        let tol = self.timebase.frame_duration_seconds() * 0.5 + 1e-6;
        let track = self
            .track_mut(track_id)
            .ok_or_else(|| format!("track '{track_id}' not found"))?;
        let idx_a = track
            .clips
            .iter()
            .position(|c| c.id == first_clip_id)
            .ok_or_else(|| format!("clip '{first_clip_id}' not found in track '{track_id}'"))?;
        let idx_b = track
            .clips
            .iter()
            .position(|c| c.id == second_clip_id)
            .ok_or_else(|| format!("clip '{second_clip_id}' not found in track '{track_id}'"))?;

        let (first, second) =
            if track.clips[idx_a].start_seconds <= track.clips[idx_b].start_seconds {
                (&track.clips[idx_a], &track.clips[idx_b])
            } else {
                (&track.clips[idx_b], &track.clips[idx_a])
            };

        if !first.source.is_compatible_for_join(&second.source) {
            return Err(format!(
                "cannot join incompatible clips '{}' and '{}'",
                first.id, second.id
            ));
        }

        let gap = (second.start_seconds - first.end_seconds()).abs();
        if gap > tol {
            return Err(format!(
                "clips '{}' and '{}' are not adjacent (gap = {gap:.4}s > tolerance {tol:.4}s)",
                first.id, second.id
            ));
        }

        if (first.speed - second.speed).abs() > 1e-6
            || first.reverse != second.reverse
            || first.loop_mode != second.loop_mode
        {
            return Err(format!(
                "clips '{}' and '{}' have incompatible speed, reverse, or loop settings",
                first.id, second.id
            ));
        }

        let mut joined = first.clone();
        joined.id = joined_id.to_string();
        joined.duration_seconds = second.end_seconds() - first.start_seconds;
        joined.offset_seconds = if !first.is_effectively_reversed() {
            first.offset_seconds
        } else {
            second.offset_seconds
        };
        joined.source_out_seconds = match (first.source_out_seconds, second.source_out_seconds) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        // Shift and merge time_remap keyframes if present.
        if !second.time_remap.is_empty() {
            let shift = second.start_seconds - first.start_seconds;
            for kf in &second.time_remap {
                let shifted = TimeRemapKeyframe {
                    at_seconds: kf.at_seconds + shift,
                    source_time_seconds: kf.source_time_seconds,
                    easing: kf.easing,
                };
                if joined
                    .time_remap
                    .last()
                    .map(|last| (last.at_seconds - shifted.at_seconds).abs() > TIME_EPS)
                    .unwrap_or(true)
                {
                    joined.time_remap.push(shifted);
                }
            }
        }

        let (lo, hi) = if idx_a < idx_b {
            (idx_a, idx_b)
        } else {
            (idx_b, idx_a)
        };
        track.clips.remove(hi);
        track.clips.remove(lo);
        track.clips.insert(lo, joined.clone());
        Ok(joined)
    }

    /// Return all markers intersecting `[start_seconds, end_seconds)`.
    pub fn markers_in_range(&self, start_seconds: f64, end_seconds: f64) -> Vec<&CompiledMarker> {
        self.markers
            .iter()
            .filter(|m| {
                if m.is_range() {
                    m.time_seconds < end_seconds - TIME_EPS
                        && m.end_seconds() > start_seconds + TIME_EPS
                } else {
                    m.time_seconds + TIME_EPS >= start_seconds
                        && m.time_seconds < end_seconds - TIME_EPS
                }
            })
            .collect()
    }

    /// Return all named events occurring in `[start_seconds, end_seconds)`.
    pub fn events_in_range(
        &self,
        start_seconds: f64,
        end_seconds: f64,
    ) -> Vec<&CompiledTimelineEvent> {
        self.events
            .iter()
            .filter(|e| {
                e.time_seconds + TIME_EPS >= start_seconds
                    && e.time_seconds < end_seconds - TIME_EPS
            })
            .collect()
    }

    /// Find a marker timestamp by id or name.
    pub fn marker_time(&self, id_or_name: &str) -> Option<f64> {
        self.markers
            .iter()
            .find(|m| m.id == id_or_name || m.name == id_or_name)
            .map(|m| m.time_seconds)
    }
}
