use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::animation::{
    AnimationEngine, EvaluatedProperties, Gradient as AnimGradient, GradientKind,
    GradientStop as AnimGradientStop, PathPoints, PropertyId,
};
use crate::graphics::paint::Paint;
use crate::graphics::{FillRule, Path as GPath, StrokePaint, TextAlign};
use crate::lang::ir::{
    AssetKind, BlendMode, CompiledComposition, CompiledObject, CompiledProject, CompiledSequence,
    CompiledSprite, CompiledTextSpan, ObjectKind, TextRevealSpec, TrimSpec,
};
use crate::lang::units::RgbaColor;

use super::model::{
    ClipSource, CompiledClip, CompiledMarker, CompiledTimeline, CompiledTimelineEvent,
    CompiledTrack, LoopMode, TimeRemapKeyframe,
};
use super::timebase::Timebase;

const TIME_EPS: f64 = 1e-9;
const MAX_NESTING_DEPTH: usize = 32;

/// Result of pure, stateless time mapping for a clip at a given timeline timestamp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MappedClipTime {
    /// Elapsed time inside the clip on the parent timeline (`t - clip.start`).
    pub clip_elapsed_seconds: f64,
    /// Mapped timestamp inside the clip's source (seconds).
    pub source_time_seconds: f64,
    /// Frame index in the clip source's timebase.
    pub source_frame: i64,
    /// Zero-based loop iteration index.
    pub loop_iteration: u32,
    /// True if playback was frozen at this timestamp.
    pub is_frozen: bool,
    /// True if playback direction is currently reversed at this timestamp.
    pub is_reversed: bool,
    /// True if time remapping curve governed this timestamp.
    pub is_time_remapped: bool,
}

/// Resolved transform & appearance of a single object at a specific timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedObjectState {
    pub id: String,
    pub path: String,
    pub kind: ObjectKind,
    pub name: Option<String>,
    pub visible: bool,
    pub position: [f32; 2],
    /// World Z coordinate for native 3D objects.
    pub z: f32,
    pub size: [f32; 2],
    pub radius: Option<f32>,
    pub scale: [f32; 2],
    pub scale_z: f32,
    pub rotation_deg: f32,
    pub rotation_x_deg: f32,
    pub rotation_y_deg: f32,
    pub opacity: f32,
    pub fill: Option<RgbaColor>,
    pub color: Option<RgbaColor>,
    pub stroke: Option<RgbaColor>,
    pub stroke_width: Option<f32>,
    pub font_size: Option<f32>,
    pub font_path: Option<PathBuf>,
    pub font_weight: Option<f32>,
    pub font_fallback_paths: Vec<PathBuf>,
    pub text: Option<String>,
    pub image_path: Option<PathBuf>,
    /// Sprite-sheet animation, when this object is a sprite.
    pub sprite: Option<CompiledSprite>,
    /// Image sequence, when this object references a sequence asset.
    pub sequence: Option<CompiledSequence>,
    /// Anchor point (local px) the position refers to.
    pub anchor: [f32; 2],
    /// False when the object fell back to the default 160x100 box.
    pub size_authored: bool,
    /// Vector shape geometry in local coordinates.
    pub shape_path: Option<GPath>,
    pub fill_rule: FillRule,
    pub clip_path: Option<GPath>,
    pub trims: Vec<TrimSpec>,
    pub fill_paint: Option<Paint>,
    pub strokes: Vec<StrokePaint>,
    pub align: TextAlign,
    pub letter_spacing: f32,
    pub line_height: f32,
    pub wrap: bool,
    pub max_width: Option<f32>,
    pub spans: Vec<CompiledTextSpan>,
    pub reveal: Option<TextRevealSpec>,
    pub text_path: Option<GPath>,
    pub text_path_offset: f64,
    /// Animated path points (from `path` animation tracks), when present.
    pub path_points: Option<PathPoints>,
    /// Per-object effects applied to the object's isolated layer.
    pub effects: crate::compositing::EffectChain,
    pub blend_mode: BlendMode,
    pub source_time_seconds: f64,
    pub source_frame: i64,
    /// Native 3D mesh (for `type: mesh` objects).
    pub mesh: Option<std::sync::Arc<crate::three_d::CompiledMesh>>,
    /// Native 3D light parameters (for `type: light` objects).
    pub light: Option<std::sync::Arc<crate::three_d::CompiledLight>>,
}

/// Evaluated state of an active clip at a specific timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedClipState {
    pub clip_id: String,
    pub clip_name: String,
    pub track_id: String,
    pub track_order: i32,
    pub clip_order: i32,
    pub full_path: String,
    pub source: ClipSource,
    pub blend_mode: BlendMode,
    pub effective_opacity: f32,
    pub effective_visible: bool,
    /// Timeline timestamp in seconds (parent timeline).
    pub timeline_time_seconds: f64,
    /// Frame index in the parent timeline's timebase.
    pub timeline_frame: i64,
    /// Source timebase (from referenced composition/timeline, or parent timeline).
    pub source_timebase: Timebase,
    /// Pure mapped time result.
    pub time_map: MappedClipTime,
    /// Zero-based index among simultaneously active clips on the same track.
    pub overlap_index: usize,
    /// Total number of simultaneously active clips on the same track.
    pub overlap_count: usize,
    /// Evaluated objects produced by this clip (flattened in draw order).
    pub objects: Vec<EvaluatedObjectState>,
    /// Nested composition/timeline evaluation, if this clip references a nested timeline.
    pub nested_timeline: Option<Box<EvaluatedTimelineState>>,
}

/// Evaluated state of a track at a specific timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedTrackState {
    pub track_id: String,
    pub track_name: String,
    pub order: i32,
    pub visible: bool,
    pub muted: bool,
    pub locked: bool,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub active_clips: Vec<EvaluatedClipState>,
}

/// Complete deterministic snapshot of a timeline at a single timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedTimelineState {
    pub timeline_id: String,
    pub timeline_name: String,
    pub timebase: Timebase,
    /// Requested timestamp (before timeline loop/reverse mapping).
    pub requested_time_seconds: f64,
    /// Effective evaluated timestamp (after timeline loop/reverse mapping).
    pub effective_time_seconds: f64,
    /// Frame index in the timeline's timebase for `requested_time_seconds`.
    pub frame: i64,
    /// Frame index in the timeline's timebase for `effective_time_seconds`.
    pub effective_frame: i64,
    pub timecode: String,
    pub loop_iteration: u32,
    pub in_range: bool,
    pub in_work_area: bool,
    pub background: Option<RgbaColor>,
    /// All tracks (in ascending order) with their active clips.
    pub tracks: Vec<EvaluatedTrackState>,
    /// Flat draw-ordered list of active clips across all visible tracks.
    pub active_clips: Vec<EvaluatedClipState>,
    /// Complete flattened draw-ordered scene objects across all active clips.
    pub scene_objects: Vec<EvaluatedObjectState>,
    /// Markers active at this timestamp/frame.
    pub active_markers: Vec<CompiledMarker>,
    /// Named events triggered at this timestamp/frame.
    pub active_events: Vec<CompiledTimelineEvent>,
}

/// Stateless, deterministic timeline evaluator.
///
/// Computes the complete scene state for any timestamp or frame index directly
/// without evaluating previous frames or mutating any internal state.
pub struct TimelineEvaluator<'a> {
    project: &'a CompiledProject,
}

impl<'a> TimelineEvaluator<'a> {
    pub fn new(project: &'a CompiledProject) -> Self {
        Self { project }
    }

    /// Evaluate a timeline at an exact timestamp (seconds).
    pub fn evaluate_at(
        &self,
        timeline_id: Option<&str>,
        timestamp_seconds: f64,
    ) -> Result<EvaluatedTimelineState> {
        let timeline = self.project.timeline(timeline_id).ok_or_else(|| {
            anyhow::anyhow!(
                "timeline '{}' not found",
                timeline_id.unwrap_or("<default>")
            )
        })?;
        if !timestamp_seconds.is_finite() {
            bail!("timestamp must be finite, got {timestamp_seconds}");
        }
        let mut stack = vec![format!("timeline:{}", timeline.id)];
        self.eval_timeline_internal(timeline, timestamp_seconds, 1.0, true, "", &mut stack, 0)
    }

    /// Evaluate a timeline at an exact integer frame index (in the timeline's timebase).
    pub fn evaluate_frame(
        &self,
        timeline_id: Option<&str>,
        frame_index: i64,
    ) -> Result<EvaluatedTimelineState> {
        let timeline = self.project.timeline(timeline_id).ok_or_else(|| {
            anyhow::anyhow!(
                "timeline '{}' not found",
                timeline_id.unwrap_or("<default>")
            )
        })?;
        let ts = timeline.timebase.frame_to_seconds(frame_index);
        self.evaluate_at(timeline_id, ts)
    }

    /// Evaluate every frame inside `[start_frame, end_frame)` deterministically.
    pub fn evaluate_frame_range(
        &self,
        timeline_id: Option<&str>,
        start_frame: i64,
        end_frame: i64,
    ) -> Result<Vec<EvaluatedTimelineState>> {
        let mut out = Vec::new();
        for f in start_frame..end_frame {
            out.push(self.evaluate_frame(timeline_id, f)?);
        }
        Ok(out)
    }

    /// Evaluate every frame in the timeline's work area.
    pub fn evaluate_work_area_frames(
        &self,
        timeline_id: Option<&str>,
    ) -> Result<Vec<EvaluatedTimelineState>> {
        let timeline = self.project.timeline(timeline_id).ok_or_else(|| {
            anyhow::anyhow!(
                "timeline '{}' not found",
                timeline_id.unwrap_or("<default>")
            )
        })?;
        let (start, end) = timeline.work_area_frame_range();
        self.evaluate_frame_range(timeline_id, start, end)
    }

    /// Pure function that maps a clip's timeline timestamp to its source timestamp and frame.
    pub fn map_clip_time(
        clip: &CompiledClip,
        timeline_time_seconds: f64,
        source_timebase: &Timebase,
    ) -> MappedClipTime {
        let elapsed = (timeline_time_seconds - clip.start_seconds).max(0.0);

        // 1. Whole-clip freeze frame takes highest precedence.
        if let Some(freeze_t) = clip.freeze_frame_seconds {
            let clamped = freeze_t.max(0.0);
            return MappedClipTime {
                clip_elapsed_seconds: elapsed,
                source_time_seconds: clamped,
                source_frame: source_timebase.seconds_to_frame_floor(clamped),
                loop_iteration: 0,
                is_frozen: true,
                is_reversed: clip.is_effectively_reversed(),
                is_time_remapped: false,
            };
        }

        // 2. Check freeze-frame ranges in clip-local elapsed time.
        for fr in &clip.freeze_ranges {
            let fr_end = fr.at_seconds + fr.duration_seconds.max(0.0);
            if elapsed + TIME_EPS >= fr.at_seconds && elapsed < fr_end - TIME_EPS {
                let held_src = fr
                    .source_time_seconds
                    .unwrap_or_else(|| Self::map_base_source_time(clip, fr.at_seconds).0)
                    .max(0.0);
                return MappedClipTime {
                    clip_elapsed_seconds: elapsed,
                    source_time_seconds: held_src,
                    source_frame: source_timebase.seconds_to_frame_floor(held_src),
                    loop_iteration: 0,
                    is_frozen: true,
                    is_reversed: clip.is_effectively_reversed(),
                    is_time_remapped: !clip.time_remap.is_empty(),
                };
            }
        }

        // 3. Time remapping curve (if defined) maps elapsed -> source time directly.
        if !clip.time_remap.is_empty() {
            let (raw_src, is_rev) = eval_time_remap(&clip.time_remap, elapsed);
            let cycle = clip.source_cycle_duration();
            let (final_src, iter, loop_rev) =
                apply_loop_mode(raw_src.max(0.0), cycle, clip.loop_mode, clip.loop_count);
            let effective_rev = if loop_rev { !is_rev } else { is_rev };
            return MappedClipTime {
                clip_elapsed_seconds: elapsed,
                source_time_seconds: final_src,
                source_frame: source_timebase.seconds_to_frame_floor(final_src),
                loop_iteration: iter,
                is_frozen: false,
                is_reversed: effective_rev,
                is_time_remapped: true,
            };
        }

        // 4. Standard speed / offset / loop / reverse mapping.
        let (source_time, iter, is_rev) = Self::map_base_source_time(clip, elapsed);
        MappedClipTime {
            clip_elapsed_seconds: elapsed,
            source_time_seconds: source_time,
            source_frame: source_timebase.seconds_to_frame_floor(source_time),
            loop_iteration: iter,
            is_frozen: false,
            is_reversed: is_rev,
            is_time_remapped: false,
        }
    }

    fn map_base_source_time(clip: &CompiledClip, elapsed: f64) -> (f64, u32, bool) {
        let speed = clip.speed_magnitude();
        let scaled = elapsed * speed;
        let base_reversed = clip.is_effectively_reversed();
        let cycle = clip.source_cycle_duration();

        let (looped, iter, ping_pong_rev) = match (cycle, clip.loop_mode) {
            (Some(cyc), mode) if mode != LoopMode::None => {
                apply_loop_mode(scaled, Some(cyc), mode, clip.loop_count)
            }
            _ => (scaled, 0, false),
        };

        let is_reversed = if ping_pong_rev {
            !base_reversed
        } else {
            base_reversed
        };

        let raw_source = if base_reversed {
            let span = if clip.loop_mode != LoopMode::None {
                cycle.unwrap_or(clip.duration_seconds * speed)
            } else {
                clip.source_out_seconds
                    .map(|out| (out - clip.offset_seconds).max(0.0))
                    .unwrap_or(clip.duration_seconds * speed)
            };
            let start_edge = clip.offset_seconds + span;
            (start_edge - looped).max(clip.offset_seconds).max(0.0)
        } else {
            (clip.offset_seconds + looped).max(0.0)
        };

        (raw_source, iter, is_reversed)
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_timeline_internal(
        &self,
        timeline: &CompiledTimeline,
        requested_time: f64,
        parent_opacity: f32,
        parent_visible: bool,
        path_prefix: &str,
        stack: &mut Vec<String>,
        depth: usize,
    ) -> Result<EvaluatedTimelineState> {
        if depth > MAX_NESTING_DEPTH {
            bail!(
                "maximum nesting depth ({MAX_NESTING_DEPTH}) exceeded while evaluating timeline '{}'",
                timeline.id
            );
        }

        let in_range = timeline.range.contains_half_open(requested_time);
        let in_work_area = timeline.work_area.contains_half_open(requested_time);

        // Apply timeline-level looping & reverse playback over timeline duration.
        let cycle = if timeline.duration_seconds > TIME_EPS {
            Some(timeline.duration_seconds)
        } else {
            None
        };
        let clamped_req = requested_time.max(0.0);
        let (mapped_t, loop_iter, ping_pong_rev) =
            apply_loop_mode(clamped_req, cycle, timeline.loop_mode, None);
        let effective_time = if timeline.reverse ^ ping_pong_rev {
            if let Some(cyc) = cycle {
                (cyc - mapped_t).clamp(0.0, cyc)
            } else {
                mapped_t
            }
        } else {
            mapped_t
        };

        let frame = timeline.timebase.seconds_to_frame_floor(requested_time);
        let effective_frame = timeline.timebase.seconds_to_frame_floor(effective_time);
        let timecode = timeline.timebase.format_timecode(frame);

        let frame_start = timeline.timebase.frame_to_seconds(effective_frame);
        let frame_end = frame_start + timeline.timebase.frame_duration_seconds();

        let active_markers: Vec<CompiledMarker> = timeline
            .markers
            .iter()
            .filter(|m| {
                if m.is_range() {
                    m.time_seconds <= effective_time + TIME_EPS
                        && m.end_seconds() > effective_time + TIME_EPS
                } else {
                    m.time_seconds + TIME_EPS >= frame_start
                        && m.time_seconds < frame_end - TIME_EPS
                }
            })
            .cloned()
            .collect();

        let active_events: Vec<CompiledTimelineEvent> = timeline
            .events
            .iter()
            .filter(|e| {
                e.time_seconds + TIME_EPS >= frame_start && e.time_seconds < frame_end - TIME_EPS
            })
            .cloned()
            .collect();

        let mut evaluated_tracks = Vec::with_capacity(timeline.tracks.len());
        let mut flat_clips = Vec::new();
        let mut scene_objects = Vec::new();

        for track in &timeline.tracks {
            let track_visible = parent_visible && track.visible && !track.muted;
            let track_opacity = (parent_opacity * track.opacity).clamp(0.0, 1.0);

            // Find all active clips on this track, sorted deterministically by (order, declaration_index, id).
            let mut active_refs: Vec<&CompiledClip> = track
                .clips
                .iter()
                .filter(|c| c.is_active_at(effective_time))
                .collect();
            active_refs.sort_by(|a, b| {
                (a.order, a.declaration_index, a.id.as_str()).cmp(&(
                    b.order,
                    b.declaration_index,
                    b.id.as_str(),
                ))
            });

            let overlap_count = active_refs.len();
            let mut eval_clips = Vec::with_capacity(overlap_count);

            for (overlap_index, clip) in active_refs.into_iter().enumerate() {
                let eval_clip = self.eval_clip(
                    timeline,
                    track,
                    clip,
                    effective_time,
                    effective_frame,
                    track_opacity,
                    track_visible,
                    overlap_index,
                    overlap_count,
                    path_prefix,
                    stack,
                    depth,
                )?;
                if eval_clip.effective_visible {
                    scene_objects.extend(eval_clip.objects.clone());
                }
                flat_clips.push(eval_clip.clone());
                eval_clips.push(eval_clip);
            }

            evaluated_tracks.push(EvaluatedTrackState {
                track_id: track.id.clone(),
                track_name: track.name.clone(),
                order: track.order,
                visible: track.visible,
                muted: track.muted,
                locked: track.locked,
                opacity: track.opacity,
                blend_mode: track.blend_mode,
                active_clips: eval_clips,
            });
        }

        Ok(EvaluatedTimelineState {
            timeline_id: timeline.id.clone(),
            timeline_name: timeline.name.clone(),
            timebase: timeline.timebase,
            requested_time_seconds: requested_time,
            effective_time_seconds: effective_time,
            frame,
            effective_frame,
            timecode,
            loop_iteration: loop_iter,
            in_range,
            in_work_area,
            background: timeline
                .background
                .or(Some(self.project.settings.background)),
            tracks: evaluated_tracks,
            active_clips: flat_clips,
            scene_objects,
            active_markers,
            active_events,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_clip(
        &self,
        parent_timeline: &CompiledTimeline,
        track: &CompiledTrack,
        clip: &CompiledClip,
        timeline_time: f64,
        timeline_frame: i64,
        track_opacity: f32,
        track_visible: bool,
        overlap_index: usize,
        overlap_count: usize,
        path_prefix: &str,
        stack: &mut Vec<String>,
        depth: usize,
    ) -> Result<EvaluatedClipState> {
        let clip_opacity = (track_opacity * clip.opacity).clamp(0.0, 1.0);
        let clip_visible = track_visible && clip.visible;
        let blend_mode = clip.blend_mode.unwrap_or(track.blend_mode);
        let full_path = if path_prefix.is_empty() {
            clip.id.clone()
        } else {
            format!("{path_prefix}::{}", clip.id)
        };

        let source_timebase = match &clip.source {
            ClipSource::Composition { id } => self
                .project
                .composition(Some(id))
                .map(|c| c.timebase)
                .unwrap_or(parent_timeline.timebase),
            ClipSource::Layer { composition_id, .. } => self
                .project
                .composition(Some(composition_id))
                .map(|c| c.timebase)
                .unwrap_or(parent_timeline.timebase),
            ClipSource::Timeline { id } => self
                .project
                .timeline(Some(id))
                .map(|t| t.timebase)
                .unwrap_or(parent_timeline.timebase),
            ClipSource::Asset { .. } | ClipSource::Solid { .. } => parent_timeline.timebase,
        };

        let time_map = Self::map_clip_time(clip, timeline_time, &source_timebase);

        let mut objects = Vec::new();
        let mut nested_timeline_state = None;

        match &clip.source {
            ClipSource::Composition { id } => {
                let comp_key = format!("comp:{id}");
                if stack.contains(&comp_key) {
                    bail!(
                        "cyclic composition reference detected: {} -> {comp_key}",
                        stack.join(" -> ")
                    );
                }
                if let Some(comp) = self.project.composition(Some(id)) {
                    stack.push(comp_key);
                    // Evaluate composition layers at mapped source time.
                    objects.extend(eval_composition_objects(
                        comp,
                        None,
                        time_map.source_time_seconds,
                        time_map.source_frame,
                        clip_opacity,
                        clip_visible,
                        blend_mode,
                        &full_path,
                    ));
                    // If the composition also contains an embedded nested timeline, evaluate it!
                    if let Some(nested_tl) = &comp.timeline {
                        let nested = self.eval_timeline_internal(
                            nested_tl,
                            time_map.source_time_seconds,
                            clip_opacity,
                            clip_visible,
                            &full_path,
                            stack,
                            depth + 1,
                        )?;
                        objects.extend(nested.scene_objects.clone());
                        nested_timeline_state = Some(Box::new(nested));
                    }
                    stack.pop();
                }
            }
            ClipSource::Layer {
                composition_id,
                layer_id,
            } => {
                if let Some(comp) = self.project.composition(Some(composition_id)) {
                    objects.extend(eval_composition_objects(
                        comp,
                        Some(layer_id.as_str()),
                        time_map.source_time_seconds,
                        time_map.source_frame,
                        clip_opacity,
                        clip_visible,
                        blend_mode,
                        &full_path,
                    ));
                }
            }
            ClipSource::Timeline { id } => {
                let tl_key = format!("timeline:{id}");
                if stack.contains(&tl_key) {
                    bail!(
                        "cyclic timeline reference detected: {} -> {tl_key}",
                        stack.join(" -> ")
                    );
                }
                if let Some(nested_tl) = self.project.timeline(Some(id)) {
                    stack.push(tl_key);
                    let nested = self.eval_timeline_internal(
                        nested_tl,
                        time_map.source_time_seconds,
                        clip_opacity,
                        clip_visible,
                        &full_path,
                        stack,
                        depth + 1,
                    )?;
                    objects.extend(nested.scene_objects.clone());
                    nested_timeline_state = Some(Box::new(nested));
                    stack.pop();
                }
            }
            ClipSource::Asset { id } => {
                if let Some(asset) = self.project.assets.get(id) {
                    objects.push(EvaluatedObjectState {
                        id: clip.id.clone(),
                        path: full_path.clone(),
                        kind: ObjectKind::Image,
                        name: Some(clip.name.clone()),
                        visible: clip_visible,
                        position: [0.0, 0.0],
                        z: 0.0,
                        size: [
                            self.project.settings.width as f32,
                            self.project.settings.height as f32,
                        ],
                        radius: None,
                        scale: [1.0, 1.0],
                        scale_z: 1.0,
                        rotation_deg: 0.0,
                        rotation_x_deg: 0.0,
                        rotation_y_deg: 0.0,
                        opacity: clip_opacity,
                        fill: None,
                        color: None,
                        stroke: None,
                        stroke_width: None,
                        font_size: None,
                        font_path: None,
                        font_weight: None,
                        font_fallback_paths: Vec::new(),
                        text: None,
                        image_path: match asset.kind {
                            AssetKind::Image => Some(asset.resolved_path.clone()),
                            _ => None,
                        },
                        sprite: None,
                        sequence: asset.sequence.clone(),
                        anchor: [0.0, 0.0],
                        shape_path: None,
                        fill_rule: FillRule::NonZero,
                        clip_path: None,
                        trims: Vec::new(),
                        fill_paint: None,
                        strokes: Vec::new(),
                        align: TextAlign::Left,
                        letter_spacing: 0.0,
                        line_height: 1.2,
                        wrap: false,
                        max_width: None,
                        spans: Vec::new(),
                        reveal: None,
                        text_path: None,
                        text_path_offset: 0.0,
                        path_points: None,
                        size_authored: false,
                        effects: crate::compositing::EffectChain::new(Vec::new()),
                        blend_mode,
                        source_time_seconds: time_map.source_time_seconds,
                        source_frame: time_map.source_frame,
                        mesh: None,
                        light: None,
                    });
                }
            }
            ClipSource::Solid { color } => {
                objects.push(EvaluatedObjectState {
                    id: clip.id.clone(),
                    path: full_path.clone(),
                    kind: ObjectKind::Rect,
                    name: Some(clip.name.clone()),
                    visible: clip_visible,
                    position: [0.0, 0.0],
                    z: 0.0,
                    size: [
                        self.project.settings.width as f32,
                        self.project.settings.height as f32,
                    ],
                    radius: None,
                    scale: [1.0, 1.0],
                    scale_z: 1.0,
                    rotation_deg: 0.0,
                    rotation_x_deg: 0.0,
                    rotation_y_deg: 0.0,
                    opacity: clip_opacity,
                    fill: Some(*color),
                    color: Some(*color),
                    stroke: None,
                    stroke_width: None,
                    font_size: None,
                    font_path: None,
                    font_weight: None,
                    font_fallback_paths: Vec::new(),
                    text: None,
                    image_path: None,
                    sprite: None,
                    sequence: None,
                    anchor: [0.0, 0.0],
                    shape_path: None,
                    fill_rule: FillRule::NonZero,
                    clip_path: None,
                    trims: Vec::new(),
                    fill_paint: Some(Paint::Solid(*color)),
                    strokes: Vec::new(),
                    align: TextAlign::Left,
                    letter_spacing: 0.0,
                    line_height: 1.2,
                    wrap: false,
                    max_width: None,
                    spans: Vec::new(),
                    reveal: None,
                    text_path: None,
                    text_path_offset: 0.0,
                    path_points: None,
                    size_authored: false,
                    effects: crate::compositing::EffectChain::new(Vec::new()),
                    blend_mode,
                    source_time_seconds: time_map.source_time_seconds,
                    source_frame: time_map.source_frame,
                    mesh: None,
                    light: None,
                });
            }
        }

        Ok(EvaluatedClipState {
            clip_id: clip.id.clone(),
            clip_name: clip.name.clone(),
            track_id: track.id.clone(),
            track_order: track.order,
            clip_order: clip.order,
            full_path,
            source: clip.source.clone(),
            blend_mode,
            effective_opacity: clip_opacity,
            effective_visible: clip_visible,
            timeline_time_seconds: timeline_time,
            timeline_frame,
            source_timebase,
            time_map,
            overlap_index,
            overlap_count,
            objects,
            nested_timeline: nested_timeline_state,
        })
    }

    /// Evaluate a single composition directly at timestamp `time_seconds`.
    pub fn evaluate_composition_at(
        &self,
        comp: &CompiledComposition,
        time_seconds: f64,
    ) -> Result<Vec<EvaluatedObjectState>> {
        let frame = comp.timebase.seconds_to_frame_floor(time_seconds);
        let mut objects = eval_composition_objects(
            comp,
            None,
            time_seconds,
            frame,
            1.0,
            true,
            BlendMode::Normal,
            &comp.id,
        );
        if let Some(nested_tl) = &comp.timeline {
            let mut stack = vec![format!("comp:{}", comp.id)];
            let nested = self.eval_timeline_internal(
                nested_tl,
                time_seconds,
                1.0,
                true,
                &comp.id,
                &mut stack,
                1,
            )?;
            objects.extend(nested.scene_objects);
        }
        Ok(objects)
    }

    /// Helper: summarize active clip IDs for quick diagnostics/testing.
    pub fn active_clip_ids(state: &EvaluatedTimelineState) -> Vec<String> {
        state
            .active_clips
            .iter()
            .map(|c| c.clip_id.clone())
            .collect()
    }

    /// Helper: build a map from clip ID to mapped source time.
    pub fn clip_source_times(state: &EvaluatedTimelineState) -> BTreeMap<String, f64> {
        state
            .active_clips
            .iter()
            .map(|c| (c.clip_id.clone(), c.time_map.source_time_seconds))
            .collect()
    }
}

impl CompiledComposition {
    /// Sample the derived audio channels for this composition at `time`.
    ///
    /// The track is decoded once and memoised on the composition, so repeated
    /// frame renders do not re-run FFmpeg.
    pub fn audio_channels_at(&self, time: f64) -> Option<crate::animation::AudioChannels> {
        let spec = self.audio_react.as_ref()?;
        {
            let guard = spec.track.lock().ok()?;
            if let Some(track) = guard.as_ref() {
                return sample_channels(track, spec, time);
            }
        }
        // A zero duration means "analyse the whole file".
        let duration = if spec.duration_seconds > 0.0 {
            spec.duration_seconds
        } else {
            crate::lipsync::probe_duration(&spec.path).ok()?
        };
        let track = crate::lipsync::analyze_file(&spec.path, spec.fps, duration).ok()?;
        let channels = sample_channels(&track, spec, time);
        if let Ok(mut guard) = spec.track.lock() {
            *guard = Some(track);
        }
        channels
    }
}

fn sample_channels(
    track: &crate::lipsync::LipSyncTrack,
    spec: &crate::lang::ir::CompiledAudioReact,
    time: f64,
) -> Option<crate::animation::AudioChannels> {
    let frame = track.sample(time + spec.offset_seconds)?;
    let g = spec.gain.max(0.0);
    Some(crate::animation::AudioChannels {
        energy: (frame.energy * g).clamp(0.0, 4.0),
        mouth_open: (frame.mouth_open * g).clamp(0.0, 4.0),
        mouth_wide: (frame.mouth_wide * g).clamp(0.0, 4.0),
        mouth_round: (frame.mouth_round * g).clamp(0.0, 4.0),
    })
}

#[allow(clippy::too_many_arguments)]
fn eval_composition_objects(
    comp: &CompiledComposition,
    layer_filter: Option<&str>,
    source_time: f64,
    source_frame: i64,
    parent_opacity: f32,
    parent_visible: bool,
    clip_blend_mode: BlendMode,
    path_prefix: &str,
) -> Vec<EvaluatedObjectState> {
    let mut out = Vec::new();
    for layer in &comp.layers {
        if let Some(target_layer) = layer_filter {
            if layer.id != target_layer {
                continue;
            }
        }
        let layer_visible = parent_visible && layer.visible;
        if !layer_visible {
            continue;
        }
        let blend = if clip_blend_mode == BlendMode::Normal {
            layer.blend_mode
        } else {
            clip_blend_mode
        };
        // Objects are compiled parents-first, so a child's animated parent is
        // already evaluated when the child is reached. We track the runtime
        // transform of each object to propagate the parent's *animation delta*
        // onto its children — without this, animating a group leaves its
        // contents behind, which breaks any character built from groups.
        let audio_channels = comp.audio_channels_at(source_time);
        let compiled_by_id: BTreeMap<&str, &CompiledObject> =
            layer.objects.iter().map(|o| (o.id.as_str(), o)).collect();
        let mut evaluated: BTreeMap<String, EvaluatedObjectState> = BTreeMap::new();
        for obj in &layer.objects {
            if !obj.effective_visible {
                continue;
            }
            let mut state = eval_object(
                obj,
                source_time,
                source_frame,
                parent_opacity,
                layer_visible,
                blend,
                path_prefix,
                audio_channels.as_ref(),
            );
            if let Some(parent_id) = obj.parent_id.as_deref() {
                if let (Some(parent), Some(parent_compiled)) =
                    (evaluated.get(parent_id), compiled_by_id.get(parent_id))
                {
                    apply_parent_delta(&mut state, parent, parent_compiled);
                }
            }
            evaluated.insert(obj.id.clone(), state.clone());
            out.push(state);
        }
    }
    out
}

/// Move a child by the delta between its parent's evaluated transform and the
/// parent's statically compiled world transform, then apply rotation about the
/// parent's origin and the parent's scale factor. This makes group-based
/// hierarchies (heads, limbs, props) animate as one unit.
fn apply_parent_delta(
    child: &mut EvaluatedObjectState,
    parent: &EvaluatedObjectState,
    parent_compiled: &CompiledObject,
) {
    let static_world = parent_compiled.transform.world_position;
    let move_x = parent.position[0] - static_world[0];
    let move_y = parent.position[1] - static_world[1];
    child.position[0] += move_x;
    child.position[1] += move_y;
    let move_z = parent.z - parent_compiled.transform.world_position_z;
    child.z += move_z;

    let rot_delta = parent.rotation_deg - parent_compiled.transform.world_rotation_deg;
    if rot_delta.abs() > 1e-6 {
        let (s, c) = rot_delta.to_radians().sin_cos();
        let ox = child.position[0] - parent.position[0];
        let oy = child.position[1] - parent.position[1];
        child.position[0] = parent.position[0] + ox * c - oy * s;
        child.position[1] = parent.position[1] + ox * s + oy * c;
        child.rotation_deg += rot_delta;
    }

    let sx = parent.scale[0].max(1e-6);
    let sy = parent.scale[1].max(1e-6);
    child.scale[0] *= sx;
    child.scale[1] *= sy;
}

#[allow(clippy::too_many_arguments)]
fn eval_object(
    obj: &CompiledObject,
    time: f64,
    source_frame: i64,
    parent_opacity: f32,
    parent_visible: bool,
    blend_mode: BlendMode,
    path_prefix: &str,
    audio: Option<&crate::animation::AudioChannels>,
) -> EvaluatedObjectState {
    let [mut x, mut y] = obj.transform.world_position;
    let mut z = obj.transform.world_position_z;
    let mut size = obj.transform.size;
    let mut opacity = obj.transform.effective_opacity;
    let mut scale_x = obj.transform.world_scale[0].max(0.0);
    let mut scale_y = obj.transform.world_scale[1].max(0.0);
    let mut scale_z = obj.transform.world_scale_z.max(0.0);
    let mut rotation = obj.transform.world_rotation_deg;
    let mut rotation_x = obj.transform.world_rotation_xyz_deg[0];
    let mut rotation_y = obj.transform.world_rotation_xyz_deg[1];
    let mut fill = obj.style.fill;
    let mut color = obj.style.color;
    let mut stroke = obj.style.stroke;
    let mut stroke_width = obj.style.stroke_width;
    let mut anchor = obj.transform.anchor;
    let mut fill_paint = obj.style.fill_paint.clone();
    let mut strokes = obj.style.strokes.clone();
    let mut path_points: Option<PathPoints> = None;
    // A child's compiled world scale is `parent_scale * own_scale`, so
    // dividing out the own scale recovers the parent's scale — needed to map a
    // local animation offset into world space.
    let parent_world_scale = [
        (obj.transform.world_scale[0] / obj.transform.scale[0].max(1e-6)).max(1e-6),
        (obj.transform.world_scale[1] / obj.transform.scale[1].max(1e-6)).max(1e-6),
    ];
    let parent_world_scale_z =
        (obj.transform.world_scale_z / obj.transform.scale_z.max(1e-6)).max(1e-6);

    let has_track = |id: &PropertyId| obj.animation_tracks.iter().any(|t| &t.property == id);

    if !obj.animation_tracks.is_empty() {
        // Seed the gradient/path bases only when a matching track exists so
        // static paints keep their exact (non-normalized) geometry.
        let base_gradient = if has_track(&PropertyId::Gradient) {
            fill_paint.as_ref().and_then(paint_to_anim_gradient)
        } else {
            None
        };
        let base_path = if has_track(&PropertyId::PathPoints) {
            obj.shape_path.as_ref().and_then(|p| {
                let subs = p.flatten(0.25);
                let first = subs.into_iter().next()?;
                Some(PathPoints {
                    points: first.points,
                    closed: first.closed,
                })
            })
        } else {
            None
        };
        let base = EvaluatedProperties {
            // Children animate against their LOCAL position; animating against
            // the world position would make `position.x: -48` jump the object
            // to x = -48 on the canvas instead of -48 relative to its parent.
            position: if obj.is_child {
                [
                    obj.transform.position[0] as f64,
                    obj.transform.position[1] as f64,
                    obj.transform.position_z as f64,
                ]
            } else {
                [x as f64, y as f64, obj.transform.world_position_z as f64]
            },
            size: [size[0] as f64, size[1] as f64],
            scale: [scale_x as f64, scale_y as f64, scale_z as f64],
            rotation_deg: [rotation_x as f64, rotation_y as f64, rotation as f64],
            opacity: opacity as f64,
            fill,
            color,
            stroke,
            stroke_width: stroke_width.map(|w| w as f64),
            anchor: [
                obj.transform.anchor[0] as f64,
                obj.transform.anchor[1] as f64,
            ],
            gradient: base_gradient,
            path: base_path,
            ..EvaluatedProperties::default()
        };
        let eval = AnimationEngine::evaluate_tracks_with_audio(
            &base,
            &obj.animation_tracks,
            time,
            30.0,
            audio,
        );
        // For a child the evaluated x/y are LOCAL, so map them through the
        // parent's compiled scale/offset to get the final world position.
        if obj.is_child {
            x = obj.transform.world_position[0]
                + (eval.position[0] as f32 - obj.transform.position[0]) * parent_world_scale[0];
            y = obj.transform.world_position[1]
                + (eval.position[1] as f32 - obj.transform.position[1]) * parent_world_scale[1];
            z = obj.transform.world_position_z
                + (eval.position[2] as f32 - obj.transform.position_z) * parent_world_scale_z;
        } else {
            x = eval.position[0] as f32;
            y = eval.position[1] as f32;
            z = eval.position[2] as f32;
        }
        size = [eval.size[0] as f32, eval.size[1] as f32];
        scale_x = eval.scale[0].max(0.0) as f32;
        scale_y = eval.scale[1].max(0.0) as f32;
        scale_z = eval.scale[2].max(0.0) as f32;
        rotation = eval.rotation_deg[2] as f32;
        rotation_x = eval.rotation_deg[0] as f32;
        rotation_y = eval.rotation_deg[1] as f32;
        opacity = eval.opacity.clamp(0.0, 1.0) as f32;
        if has_track(&PropertyId::AnchorX)
            || has_track(&PropertyId::AnchorY)
            || has_track(&PropertyId::Anchor)
        {
            anchor = [eval.anchor[0] as f32, eval.anchor[1] as f32];
        }
        fill = eval.fill;
        color = eval.color;
        stroke = eval.stroke;
        if has_track(&PropertyId::StrokeWidth) {
            stroke_width = eval.stroke_width.map(|w| w as f32);
            if let Some(w) = eval.stroke_width {
                if let Some(first) = strokes.first_mut() {
                    first.width = w.max(0.0);
                }
            }
        }
        if has_track(&PropertyId::Fill) {
            if let Some(c) = eval.fill.or(eval.color) {
                fill_paint = Some(Paint::Solid(c));
            }
        } else if has_track(&PropertyId::Color) {
            if let Some(c) = eval.color {
                let is_solid_or_none = fill_paint
                    .as_ref()
                    .map(|p| p.as_solid().is_some())
                    .unwrap_or(true);
                if is_solid_or_none {
                    fill_paint = Some(Paint::Solid(c));
                }
            }
        }
        if has_track(&PropertyId::Stroke) {
            if let Some(c) = eval.stroke {
                if let Some(first) = strokes.first_mut() {
                    if first.paint.as_solid().is_some() {
                        first.paint = Paint::Solid(c);
                    }
                }
                stroke = Some(c);
            }
        }
        if has_track(&PropertyId::Gradient) {
            if let Some(g) = &eval.gradient {
                fill_paint = Some(anim_gradient_to_paint(g, size));
            }
        }
        if has_track(&PropertyId::PathPoints) {
            path_points = eval.path.clone();
        }
    } else {
        for a in &obj.animations {
            let end = a.start_seconds + a.duration_seconds.max(0.000_001);
            let raw = ((time - a.start_seconds) / (end - a.start_seconds)).clamp(0.0, 1.0) as f32;
            let t = ease_anim(raw, &a.easing);
            let value = a.from + (a.to - a.from) * t;
            match a.property.as_str() {
                "x" | "position.x" => {
                    x = if obj.is_child {
                        obj.transform.world_position[0]
                            + (value - obj.transform.position[0]) * parent_world_scale[0]
                    } else {
                        value
                    }
                }
                "y" | "position.y" => {
                    y = if obj.is_child {
                        obj.transform.world_position[1]
                            + (value - obj.transform.position[1]) * parent_world_scale[1]
                    } else {
                        value
                    }
                }
                "z" | "position.z" => z = value,
                "opacity" => opacity = value.clamp(0.0, 1.0),
                "scale" => {
                    scale_x = value.max(0.0);
                    scale_y = value.max(0.0);
                    scale_z = value.max(0.0);
                }
                "scale.x" => scale_x = value.max(0.0),
                "scale.y" => scale_y = value.max(0.0),
                "scale.z" => scale_z = value.max(0.0),
                "rotation" | "rotation_deg" | "rotation.z" => rotation = value,
                "rotation.x" => rotation_x = value,
                "rotation.y" => rotation_y = value,
                _ => {}
            }
        }
    }

    let final_opacity = (opacity * parent_opacity).clamp(0.0, 1.0);
    let path = if path_prefix.is_empty() {
        obj.id.clone()
    } else {
        format!("{path_prefix}::{}", obj.id)
    };

    EvaluatedObjectState {
        id: obj.id.clone(),
        path,
        kind: obj.kind.clone(),
        name: obj.name.clone(),
        visible: parent_visible && obj.effective_visible,
        position: [x, y],
        z,
        size,
        radius: obj.transform.radius,
        scale: [scale_x, scale_y],
        scale_z,
        rotation_deg: rotation,
        rotation_x_deg: rotation_x,
        rotation_y_deg: rotation_y,
        opacity: final_opacity,
        fill,
        color,
        stroke,
        stroke_width,
        font_size: obj.style.font_size,
        font_path: obj.style.font_path.clone(),
        font_weight: obj.style.font_weight,
        font_fallback_paths: obj.style.font_fallback_paths.clone(),
        text: obj.text.clone(),
        image_path: obj.image_path.clone(),
        sprite: obj.sprite.clone(),
        sequence: obj.sequence.clone(),
        anchor,
        shape_path: obj.shape_path.clone(),
        fill_rule: obj.fill_rule,
        clip_path: obj.clip_path.clone(),
        trims: obj.trims.clone(),
        fill_paint,
        strokes,
        align: obj.style.align,
        letter_spacing: obj.style.letter_spacing,
        line_height: obj.style.line_height,
        wrap: obj.style.wrap,
        max_width: obj.style.max_width,
        spans: obj.spans.clone(),
        reveal: obj.reveal,
        text_path: obj.text_path.clone(),
        text_path_offset: obj.text_path_offset,
        path_points,
        size_authored: obj.size_authored,
        effects: obj.effects.clone(),
        // Per-object blend mode wins; otherwise inherit the layer/track mode.
        blend_mode: if obj.blend_mode == BlendMode::Normal {
            blend_mode
        } else {
            obj.blend_mode
        },
        source_time_seconds: time,
        source_frame,
        mesh: obj.mesh.clone(),
        light: obj.light.clone(),
    }
}

/// Convert a graphics paint to the animation engine's gradient value
/// (linear direction becomes an angle; geometry normalized to the box).
fn paint_to_anim_gradient(paint: &Paint) -> Option<AnimGradient> {
    match paint {
        Paint::LinearGradient {
            from, to, stops, ..
        } => {
            let angle = (to[1] - from[1]).atan2(to[0] - from[0]).to_degrees() as f32;
            Some(AnimGradient {
                kind: GradientKind::Linear,
                angle_deg: angle,
                stops: stops
                    .iter()
                    .map(|s| AnimGradientStop {
                        offset: s.offset as f32,
                        color: s.color,
                    })
                    .collect(),
            })
        }
        Paint::RadialGradient { stops, .. } => Some(AnimGradient {
            kind: GradientKind::Radial,
            angle_deg: 0.0,
            stops: stops
                .iter()
                .map(|s| AnimGradientStop {
                    offset: s.offset as f32,
                    color: s.color,
                })
                .collect(),
        }),
        _ => None,
    }
}

/// Convert an animated gradient value back to a paint spanning the object
/// box (centered, sized to the box diagonal).
fn anim_gradient_to_paint(g: &AnimGradient, size: [f32; 2]) -> Paint {
    let stops: Vec<crate::graphics::PaintStop> = g
        .stops
        .iter()
        .map(|s| crate::graphics::PaintStop {
            offset: s.offset as f64,
            color: s.color,
        })
        .collect();
    let w = size[0] as f64;
    let h = size[1] as f64;
    let center = [w / 2.0, h / 2.0];
    let half_diag = ((w * w + h * h).sqrt() / 2.0).max(1.0);
    match g.kind {
        GradientKind::Linear => {
            let a = (g.angle_deg as f64).to_radians();
            let dir = [a.cos(), a.sin()];
            Paint::LinearGradient {
                from: [
                    center[0] - dir[0] * half_diag,
                    center[1] - dir[1] * half_diag,
                ],
                to: [
                    center[0] + dir[0] * half_diag,
                    center[1] + dir[1] * half_diag,
                ],
                stops,
                spread: crate::graphics::Spread::Pad,
            }
        }
        GradientKind::Radial => Paint::RadialGradient {
            center,
            radius: half_diag,
            stops,
            spread: crate::graphics::Spread::Pad,
        },
    }
}

/// Evaluate a compiled composition's layers directly at `time` (the same
/// evaluation the timeline evaluator performs for composition clips,
/// without any clip/track mapping). Used by the composition renderer.
pub fn evaluate_compiled_composition(
    comp: &CompiledComposition,
    time: f64,
) -> Vec<EvaluatedObjectState> {
    let frame = comp.timebase.seconds_to_frame_floor(time);
    eval_composition_objects(
        comp,
        None,
        time,
        frame,
        1.0,
        true,
        BlendMode::Normal,
        &comp.id,
    )
}

fn ease_anim(t: f32, name: &str) -> f32 {
    match name {
        "ease-in" => t * t,
        "ease-out" => 1.0 - (1.0 - t) * (1.0 - t),
        "ease-in-out" => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
            }
        }
        "smoothstep" => t * t * (3.0 - 2.0 * t),
        _ => t,
    }
}

/// Evaluate a sorted keyframed time-remapping curve.
/// Returns `(source_time_seconds, is_locally_reversed)`.
fn eval_time_remap(keyframes: &[TimeRemapKeyframe], elapsed: f64) -> (f64, bool) {
    if keyframes.len() == 1 {
        return (keyframes[0].source_time_seconds, false);
    }
    let first = &keyframes[0];
    if elapsed <= first.at_seconds + TIME_EPS {
        return (first.source_time_seconds, false);
    }
    let last = &keyframes[keyframes.len() - 1];
    if elapsed >= last.at_seconds - TIME_EPS {
        let prev = &keyframes[keyframes.len() - 2];
        return (
            last.source_time_seconds,
            last.source_time_seconds < prev.source_time_seconds,
        );
    }

    for pair in keyframes.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if elapsed >= a.at_seconds - TIME_EPS && elapsed <= b.at_seconds + TIME_EPS {
            let span = (b.at_seconds - a.at_seconds).max(1e-9);
            let raw = ((elapsed - a.at_seconds) / span).clamp(0.0, 1.0);
            let eased = a.easing.apply(raw);
            let val =
                a.source_time_seconds + (b.source_time_seconds - a.source_time_seconds) * eased;
            let reversed = b.source_time_seconds < a.source_time_seconds;
            return (val, reversed);
        }
    }

    (last.source_time_seconds, false)
}

/// Apply loop mode deterministically in O(1) time.
/// Returns `(mapped_time, loop_iteration, is_ping_pong_reversed)`.
pub fn apply_loop_mode(
    t: f64,
    cycle: Option<f64>,
    mode: LoopMode,
    loop_count: Option<u32>,
) -> (f64, u32, bool) {
    let Some(cyc) = cycle else {
        return (t.max(0.0), 0, false);
    };
    if cyc <= TIME_EPS {
        return (0.0, 0, false);
    }
    let time = t.max(0.0);

    match mode {
        LoopMode::None => (time, 0, false),
        LoopMode::Hold => (time.clamp(0.0, cyc), 0, false),
        LoopMode::Loop => {
            if let Some(max_loops) = loop_count {
                if max_loops > 0 && time >= cyc * max_loops as f64 - TIME_EPS {
                    return (cyc, max_loops - 1, false);
                }
            }
            let iter = ((time + TIME_EPS) / cyc).floor() as u32;
            let rem = time - (iter as f64) * cyc;
            (rem.clamp(0.0, cyc), iter, false)
        }
        LoopMode::PingPong => {
            if let Some(max_loops) = loop_count {
                if max_loops > 0 && time >= cyc * max_loops as f64 - TIME_EPS {
                    let final_rev = (max_loops - 1) % 2 == 1;
                    let end_val = if final_rev { 0.0 } else { cyc };
                    return (end_val, max_loops - 1, final_rev);
                }
            }
            let leg = ((time + TIME_EPS) / cyc).floor() as u32;
            let rem = (time - (leg as f64) * cyc).clamp(0.0, cyc);
            let is_rev = leg % 2 == 1;
            let mapped = if is_rev { cyc - rem } else { rem };
            (mapped, leg, is_rev)
        }
    }
}
