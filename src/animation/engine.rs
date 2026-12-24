use std::collections::BTreeMap;

use super::expression::{eval_expression_str, ExpressionContext};
use super::interpolate::{eval_keyframes, Interpolate};
use super::tracks::{
    AnimationEvent, AnimationEventKind, AnimationTrack, CompositionMode, Constraint, PropertyLink,
    RepeatCount,
};
use super::types::{EvaluatedProperties, PropertyId, PropertyValue};

/// Pure, stateless, deterministic property animation evaluator.
pub struct AnimationEngine;

impl AnimationEngine {
    /// Evaluates a list of tracks on top of `base` at an arbitrary timestamp `time_seconds`.
    pub fn evaluate_tracks(
        base: &EvaluatedProperties,
        tracks: &[AnimationTrack],
        time_seconds: f64,
        fps: f64,
    ) -> EvaluatedProperties {
        Self::evaluate_tracks_with_audio(base, tracks, time_seconds, fps, None)
    }

    /// Evaluate tracks with optional audio-derived channels exposed to every
    /// `expression` (available as `audio.energy`, `mouth_open`, …).
    pub fn evaluate_tracks_with_audio(
        base: &EvaluatedProperties,
        tracks: &[AnimationTrack],
        time_seconds: f64,
        fps: f64,
        audio: Option<&super::expression::AudioChannels>,
    ) -> EvaluatedProperties {
        let mut props = base.clone();

        // A property is "owned" by the last track that has started. Tracks that
        // have not started yet must not contribute their initial keyframe value
        // (that is what made layered text/objects stack and stay visible). If a
        // property has no started track yet, its first track supplies the
        // pre-animation value so objects stay hidden until they animate in.
        let mut started_props: std::collections::HashSet<PropertyId> =
            std::collections::HashSet::new();
        for track in tracks {
            if time_seconds >= track.playback.delay_seconds {
                started_props.insert(track.property.clone());
            }
        }
        let mut initial_done: std::collections::HashSet<PropertyId> =
            std::collections::HashSet::new();

        for track in tracks {
            let not_started = time_seconds < track.playback.delay_seconds;
            if not_started {
                if started_props.contains(&track.property) {
                    // A started track for this property owns it; skip the
                    // not-yet-started one so it cannot overwrite it.
                    continue;
                }
                if !initial_done.insert(track.property.clone()) {
                    // Already supplied the pre-animation value for this property.
                    continue;
                }
            }

            let d = track.cycle_duration();
            let (local_t, _active, iter) = track.map_time(time_seconds);
            let progress = if d > 0.0 {
                (local_t / d).clamp(0.0, 1.0)
            } else {
                1.0
            };

            let evaluated_val = if let Some(expr) = &track.expression {
                let mut ctx = ExpressionContext::default();
                ctx.set("time", time_seconds);
                ctx.set("t", local_t);
                ctx.set("duration", d);
                ctx.set("progress", progress);
                ctx.set("fps", fps);
                ctx.set("frame", time_seconds * fps);
                ctx.set("iteration", iter as f64);
                let base_scalar = Self::get_property(&props, &track.property)
                    .and_then(|v| v.as_scalar())
                    .unwrap_or(0.0);
                let kf_scalar = eval_keyframes(&track.keyframes, local_t)
                    .and_then(|v| v.as_scalar())
                    .unwrap_or(base_scalar);
                ctx.set("value", kf_scalar);
                if let Some(channels) = audio {
                    ctx.merge_audio_channels(channels);
                }
                match eval_expression_str(expr, &ctx) {
                    Ok(v) if v.is_finite() => Some(PropertyValue::Scalar(v)),
                    _ => eval_keyframes(&track.keyframes, local_t),
                }
            } else {
                eval_keyframes(&track.keyframes, local_t)
            };

            if let Some(val) = evaluated_val {
                Self::apply_property_value(
                    &mut props,
                    &track.property,
                    val,
                    track.playback.composition,
                );
            }
        }

        props
    }

    /// Evaluates property links across a map of object ID -> EvaluatedProperties.
    pub fn apply_links(
        objects: &mut BTreeMap<String, EvaluatedProperties>,
        links: &[(String, PropertyLink)],
        time_seconds: f64,
        fps: f64,
    ) {
        for (target_obj_id, link) in links {
            let source_val = objects
                .get(&link.source_object)
                .and_then(|src| Self::get_property(src, &link.source_property));

            let Some(src_val) = source_val else {
                continue;
            };

            let linked_val = match &link.expression {
                Some(expr) => {
                    let mut ctx = ExpressionContext::default();
                    ctx.set("time", time_seconds);
                    ctx.set("fps", fps);
                    ctx.set("frame", time_seconds * fps);
                    ctx.set("value", src_val.as_scalar().unwrap_or(0.0));
                    if let Some(v2) = src_val.as_vec2() {
                        ctx.set("x", v2[0]);
                        ctx.set("y", v2[1]);
                    }
                    match eval_expression_str(expr, &ctx) {
                        Ok(v) if v.is_finite() => PropertyValue::Scalar(v),
                        _ => src_val,
                    }
                }
                None => match src_val {
                    PropertyValue::Scalar(s) => PropertyValue::Scalar(s * link.scale + link.offset),
                    PropertyValue::Vec2([x, y]) => PropertyValue::Vec2([
                        x * link.scale + link.offset,
                        y * link.scale + link.offset,
                    ]),
                    PropertyValue::Vec3([x, y, z]) => PropertyValue::Vec3([
                        x * link.scale + link.offset,
                        y * link.scale + link.offset,
                        z * link.scale + link.offset,
                    ]),
                    other => other,
                },
            };

            if let Some(target_props) = objects.get_mut(target_obj_id) {
                Self::apply_property_value(
                    target_props,
                    &link.target_property,
                    linked_val,
                    CompositionMode::Replace,
                );
            }
        }
    }

    /// Applies deterministic constraints to an object's evaluated properties.
    pub fn apply_constraints(props: &mut EvaluatedProperties, constraints: &[Constraint]) {
        for c in constraints {
            match c {
                Constraint::Clamp { property, min, max } => {
                    if let Some(PropertyValue::Scalar(v)) = Self::get_property(props, property) {
                        Self::apply_property_value(
                            props,
                            property,
                            PropertyValue::Scalar(v.clamp(*min, *max)),
                            CompositionMode::Replace,
                        );
                    }
                }
                Constraint::LockAxis { property, value } => {
                    Self::apply_property_value(
                        props,
                        property,
                        PropertyValue::Scalar(*value),
                        CompositionMode::Replace,
                    );
                }
                Constraint::MaintainDistance {
                    target_position,
                    distance,
                } => {
                    let dx = props.position[0] - target_position[0];
                    let dy = props.position[1] - target_position[1];
                    let dz = props.position[2] - target_position[2];
                    let len = (dx * dx + dy * dy + dz * dz).sqrt();
                    if len > 1e-9 {
                        let scale = distance / len;
                        props.position = [
                            target_position[0] + dx * scale,
                            target_position[1] + dy * scale,
                            target_position[2] + dz * scale,
                        ];
                    } else {
                        props.position = [
                            target_position[0] + *distance,
                            target_position[1],
                            target_position[2],
                        ];
                    }
                }
                Constraint::LookAt { target_position } => {
                    let dx = target_position[0] - props.position[0];
                    let dy = target_position[1] - props.position[1];
                    props.rotation_deg[2] = dy.atan2(dx).to_degrees();
                }
            }
        }
    }

    /// Computes deterministic animation events occurring in `[start_t, end_t]`.
    pub fn events_in_range(
        tracks: &[AnimationTrack],
        start_t: f64,
        end_t: f64,
    ) -> Vec<AnimationEvent> {
        let mut events = Vec::new();
        if end_t < start_t {
            return events;
        }
        for track in tracks {
            let d = track.cycle_duration();
            let t0 = track.playback.delay_seconds;
            if t0 >= start_t && t0 <= end_t {
                events.push(AnimationEvent {
                    time_seconds: t0,
                    track_id: track.id.clone(),
                    kind: AnimationEventKind::OnStart,
                });
            }

            let max_cycles: Option<u32> = match track.playback.repeat {
                RepeatCount::Once => Some(1),
                RepeatCount::Finite(n) => Some(n.max(1)),
                RepeatCount::Infinite => None,
            };

            if let Some(limit) = max_cycles {
                for iter in 1..limit {
                    let rep_t = t0 + (iter as f64) * d;
                    if rep_t >= start_t && rep_t <= end_t {
                        events.push(AnimationEvent {
                            time_seconds: rep_t,
                            track_id: track.id.clone(),
                            kind: AnimationEventKind::OnRepeat { iteration: iter },
                        });
                    }
                }
                let end_time = t0 + (limit as f64) * d;
                if end_time >= start_t && end_time <= end_t {
                    events.push(AnimationEvent {
                        time_seconds: end_time,
                        track_id: track.id.clone(),
                        kind: AnimationEventKind::OnComplete,
                    });
                }
            } else if d > 0.0 && end_t >= t0 {
                let first_iter = (((start_t - t0) / d).ceil().max(1.0)) as u32;
                let last_iter = (((end_t - t0) / d).floor().max(0.0)) as u32;
                for iter in first_iter..=last_iter {
                    let rep_t = t0 + (iter as f64) * d;
                    if rep_t >= start_t && rep_t <= end_t {
                        events.push(AnimationEvent {
                            time_seconds: rep_t,
                            track_id: track.id.clone(),
                            kind: AnimationEventKind::OnRepeat { iteration: iter },
                        });
                    }
                }
            }

            for cb in &track.callbacks {
                if let Some(at) = cb.at_seconds {
                    let abs_t = t0 + at;
                    if abs_t >= start_t && abs_t <= end_t {
                        events.push(AnimationEvent {
                            time_seconds: abs_t,
                            track_id: track.id.clone(),
                            kind: cb.event.clone(),
                        });
                    }
                }
            }
        }
        events.sort_by(|a, b| {
            a.time_seconds
                .partial_cmp(&b.time_seconds)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        events
    }

    pub fn get_property(props: &EvaluatedProperties, id: &PropertyId) -> Option<PropertyValue> {
        match id {
            PropertyId::PositionX => Some(PropertyValue::Scalar(props.position[0])),
            PropertyId::PositionY => Some(PropertyValue::Scalar(props.position[1])),
            PropertyId::PositionZ => Some(PropertyValue::Scalar(props.position[2])),
            PropertyId::Position => Some(PropertyValue::Vec3(props.position)),
            PropertyId::Width => Some(PropertyValue::Scalar(props.size[0])),
            PropertyId::Height => Some(PropertyValue::Scalar(props.size[1])),
            PropertyId::Size => Some(PropertyValue::Vec2(props.size)),
            PropertyId::Scale => Some(PropertyValue::Scalar(props.scale[0])),
            PropertyId::ScaleX => Some(PropertyValue::Scalar(props.scale[0])),
            PropertyId::ScaleY => Some(PropertyValue::Scalar(props.scale[1])),
            PropertyId::ScaleZ => Some(PropertyValue::Scalar(props.scale[2])),
            PropertyId::RotationX => Some(PropertyValue::Scalar(props.rotation_deg[0])),
            PropertyId::RotationY => Some(PropertyValue::Scalar(props.rotation_deg[1])),
            PropertyId::RotationZ => Some(PropertyValue::Scalar(props.rotation_deg[2])),
            PropertyId::Rotation => Some(PropertyValue::Vec3(props.rotation_deg)),
            PropertyId::Opacity => Some(PropertyValue::Scalar(props.opacity)),
            PropertyId::Fill => props.fill.map(PropertyValue::Color),
            PropertyId::Color => props.color.map(PropertyValue::Color),
            PropertyId::Stroke => props.stroke.map(PropertyValue::Color),
            PropertyId::Background => props.background.map(PropertyValue::Color),
            PropertyId::Gradient => props.gradient.clone().map(PropertyValue::Gradient),
            PropertyId::AnchorX => Some(PropertyValue::Scalar(props.anchor[0])),
            PropertyId::AnchorY => Some(PropertyValue::Scalar(props.anchor[1])),
            PropertyId::Anchor => Some(PropertyValue::Vec2(props.anchor)),
            PropertyId::PathPoints => props.path.clone().map(PropertyValue::Path),
            PropertyId::StrokeWidth => props.stroke_width.map(PropertyValue::Scalar),
            PropertyId::CameraPositionX => Some(PropertyValue::Scalar(props.camera.position[0])),
            PropertyId::CameraPositionY => Some(PropertyValue::Scalar(props.camera.position[1])),
            PropertyId::CameraPositionZ => Some(PropertyValue::Scalar(props.camera.position[2])),
            PropertyId::CameraPosition => Some(PropertyValue::Vec3(props.camera.position)),
            PropertyId::CameraTargetX => Some(PropertyValue::Scalar(props.camera.target[0])),
            PropertyId::CameraTargetY => Some(PropertyValue::Scalar(props.camera.target[1])),
            PropertyId::CameraTargetZ => Some(PropertyValue::Scalar(props.camera.target[2])),
            PropertyId::CameraTarget => Some(PropertyValue::Vec3(props.camera.target)),
            PropertyId::CameraRotationX => {
                Some(PropertyValue::Scalar(props.camera.rotation_deg[0]))
            }
            PropertyId::CameraRotationY => {
                Some(PropertyValue::Scalar(props.camera.rotation_deg[1]))
            }
            PropertyId::CameraRotationZ => {
                Some(PropertyValue::Scalar(props.camera.rotation_deg[2]))
            }
            PropertyId::CameraRotation => Some(PropertyValue::Vec3(props.camera.rotation_deg)),
            PropertyId::CameraZoom => Some(PropertyValue::Scalar(props.camera.zoom)),
            PropertyId::CameraFov => Some(PropertyValue::Scalar(props.camera.fov_deg)),
            PropertyId::Custom(name) => props.custom.get(name).cloned(),
        }
    }

    pub fn apply_property_value(
        props: &mut EvaluatedProperties,
        id: &PropertyId,
        val: PropertyValue,
        mode: CompositionMode,
    ) {
        let combine_scalar = |cur: f64, new: f64| -> f64 {
            match mode {
                CompositionMode::Replace => new,
                CompositionMode::Add => cur + new,
                CompositionMode::Multiply => cur * new,
            }
        };

        match id {
            PropertyId::PositionX => {
                if let Some(v) = val.as_scalar() {
                    props.position[0] = combine_scalar(props.position[0], v);
                }
            }
            PropertyId::PositionY => {
                if let Some(v) = val.as_scalar() {
                    props.position[1] = combine_scalar(props.position[1], v);
                }
            }
            PropertyId::PositionZ => {
                if let Some(v) = val.as_scalar() {
                    props.position[2] = combine_scalar(props.position[2], v);
                }
            }
            PropertyId::Position => {
                if let Some([x, y, z]) = val.as_vec3() {
                    props.position = [
                        combine_scalar(props.position[0], x),
                        combine_scalar(props.position[1], y),
                        combine_scalar(props.position[2], z),
                    ];
                }
            }
            PropertyId::Width => {
                if let Some(v) = val.as_scalar() {
                    props.size[0] = combine_scalar(props.size[0], v).max(0.0);
                }
            }
            PropertyId::Height => {
                if let Some(v) = val.as_scalar() {
                    props.size[1] = combine_scalar(props.size[1], v).max(0.0);
                }
            }
            PropertyId::Size => {
                if let Some([w, h]) = val.as_vec2() {
                    props.size = [
                        combine_scalar(props.size[0], w).max(0.0),
                        combine_scalar(props.size[1], h).max(0.0),
                    ];
                }
            }
            PropertyId::Scale => {
                if let Some(v) = val.as_scalar() {
                    props.scale = [
                        combine_scalar(props.scale[0], v).max(0.0),
                        combine_scalar(props.scale[1], v).max(0.0),
                        combine_scalar(props.scale[2], v).max(0.0),
                    ];
                } else if let Some([x, y, z]) = val.as_vec3() {
                    props.scale = [
                        combine_scalar(props.scale[0], x).max(0.0),
                        combine_scalar(props.scale[1], y).max(0.0),
                        combine_scalar(props.scale[2], z).max(0.0),
                    ];
                }
            }
            PropertyId::ScaleX => {
                if let Some(v) = val.as_scalar() {
                    props.scale[0] = combine_scalar(props.scale[0], v).max(0.0);
                }
            }
            PropertyId::ScaleY => {
                if let Some(v) = val.as_scalar() {
                    props.scale[1] = combine_scalar(props.scale[1], v).max(0.0);
                }
            }
            PropertyId::ScaleZ => {
                if let Some(v) = val.as_scalar() {
                    props.scale[2] = combine_scalar(props.scale[2], v).max(0.0);
                }
            }
            PropertyId::RotationX => {
                if let Some(v) = val.as_scalar() {
                    props.rotation_deg[0] = combine_scalar(props.rotation_deg[0], v);
                }
            }
            PropertyId::RotationY => {
                if let Some(v) = val.as_scalar() {
                    props.rotation_deg[1] = combine_scalar(props.rotation_deg[1], v);
                }
            }
            PropertyId::RotationZ => {
                if let Some(v) = val.as_scalar() {
                    props.rotation_deg[2] = combine_scalar(props.rotation_deg[2], v);
                }
            }
            PropertyId::Rotation => {
                if let Some([x, y, z]) = val.as_vec3() {
                    props.rotation_deg = [
                        combine_scalar(props.rotation_deg[0], x),
                        combine_scalar(props.rotation_deg[1], y),
                        combine_scalar(props.rotation_deg[2], z),
                    ];
                }
            }
            PropertyId::Opacity => {
                if let Some(v) = val.as_scalar() {
                    props.opacity = combine_scalar(props.opacity, v).clamp(0.0, 1.0);
                }
            }
            PropertyId::Fill => {
                if let Some(c) = val.as_color() {
                    props.fill = Some(c);
                }
            }
            PropertyId::Color => {
                if let Some(c) = val.as_color() {
                    props.color = Some(c);
                }
            }
            PropertyId::Stroke => {
                if let Some(c) = val.as_color() {
                    props.stroke = Some(c);
                }
            }
            PropertyId::Background => {
                if let Some(c) = val.as_color() {
                    props.background = Some(c);
                }
            }
            PropertyId::Gradient => {
                if let PropertyValue::Gradient(g) = val {
                    props.gradient = Some(g);
                }
            }
            PropertyId::AnchorX => {
                if let Some(v) = val.as_scalar() {
                    props.anchor[0] = combine_scalar(props.anchor[0], v);
                }
            }
            PropertyId::AnchorY => {
                if let Some(v) = val.as_scalar() {
                    props.anchor[1] = combine_scalar(props.anchor[1], v);
                }
            }
            PropertyId::Anchor => {
                if let Some([x, y]) = val.as_vec2() {
                    props.anchor = [
                        combine_scalar(props.anchor[0], x),
                        combine_scalar(props.anchor[1], y),
                    ];
                }
            }
            PropertyId::PathPoints => {
                if let PropertyValue::Path(p) = val {
                    props.path = Some(p);
                }
            }
            PropertyId::StrokeWidth => {
                if let Some(v) = val.as_scalar() {
                    let cur = props.stroke_width.unwrap_or(0.0);
                    props.stroke_width = Some(combine_scalar(cur, v).max(0.0));
                }
            }
            PropertyId::CameraPositionX => {
                if let Some(v) = val.as_scalar() {
                    props.camera.position[0] = combine_scalar(props.camera.position[0], v);
                }
            }
            PropertyId::CameraPositionY => {
                if let Some(v) = val.as_scalar() {
                    props.camera.position[1] = combine_scalar(props.camera.position[1], v);
                }
            }
            PropertyId::CameraPositionZ => {
                if let Some(v) = val.as_scalar() {
                    props.camera.position[2] = combine_scalar(props.camera.position[2], v);
                }
            }
            PropertyId::CameraPosition => {
                if let Some([x, y, z]) = val.as_vec3() {
                    props.camera.position = [
                        combine_scalar(props.camera.position[0], x),
                        combine_scalar(props.camera.position[1], y),
                        combine_scalar(props.camera.position[2], z),
                    ];
                }
            }
            PropertyId::CameraTargetX => {
                if let Some(v) = val.as_scalar() {
                    props.camera.target[0] = combine_scalar(props.camera.target[0], v);
                }
            }
            PropertyId::CameraTargetY => {
                if let Some(v) = val.as_scalar() {
                    props.camera.target[1] = combine_scalar(props.camera.target[1], v);
                }
            }
            PropertyId::CameraTargetZ => {
                if let Some(v) = val.as_scalar() {
                    props.camera.target[2] = combine_scalar(props.camera.target[2], v);
                }
            }
            PropertyId::CameraTarget => {
                if let Some([x, y, z]) = val.as_vec3() {
                    props.camera.target = [
                        combine_scalar(props.camera.target[0], x),
                        combine_scalar(props.camera.target[1], y),
                        combine_scalar(props.camera.target[2], z),
                    ];
                }
            }
            PropertyId::CameraRotationX => {
                if let Some(v) = val.as_scalar() {
                    props.camera.rotation_deg[0] = combine_scalar(props.camera.rotation_deg[0], v);
                }
            }
            PropertyId::CameraRotationY => {
                if let Some(v) = val.as_scalar() {
                    props.camera.rotation_deg[1] = combine_scalar(props.camera.rotation_deg[1], v);
                }
            }
            PropertyId::CameraRotationZ => {
                if let Some(v) = val.as_scalar() {
                    props.camera.rotation_deg[2] = combine_scalar(props.camera.rotation_deg[2], v);
                }
            }
            PropertyId::CameraRotation => {
                if let Some([x, y, z]) = val.as_vec3() {
                    props.camera.rotation_deg = [
                        combine_scalar(props.camera.rotation_deg[0], x),
                        combine_scalar(props.camera.rotation_deg[1], y),
                        combine_scalar(props.camera.rotation_deg[2], z),
                    ];
                }
            }
            PropertyId::CameraZoom => {
                if let Some(v) = val.as_scalar() {
                    props.camera.zoom = combine_scalar(props.camera.zoom, v).max(1e-4);
                }
            }
            PropertyId::CameraFov => {
                if let Some(v) = val.as_scalar() {
                    props.camera.fov_deg =
                        combine_scalar(props.camera.fov_deg, v).clamp(1.0, 179.0);
                }
            }
            PropertyId::Custom(name) => {
                let merged = match (props.custom.get(name), mode) {
                    (Some(cur), CompositionMode::Add) => PropertyValue::add(cur, &val),
                    (Some(cur), CompositionMode::Multiply) => {
                        match (cur.as_scalar(), val.as_scalar()) {
                            (Some(a), Some(b)) => PropertyValue::Scalar(a * b),
                            _ => val,
                        }
                    }
                    _ => val,
                };
                props.custom.insert(name.clone(), merged);
            }
        }
    }
}
