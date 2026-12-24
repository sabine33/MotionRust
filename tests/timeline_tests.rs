use std::path::Path;

use motionrust::lang::{compile_project_str, CompileOptions, ValidationMode};

const TIMELINE_ENGINE: &str = r##"schema: motionrust/v2
validation: strict
default_composition: main_stage
default_timeline: master_60fps
project:
  name: Timeline Engine Showcase
  version: 0.3.0
  description: Demonstrates multiple timelines, nested compositions, overlapping clips, time remapping, freeze frames, reverse playback, looping, markers, events, and rational timebases
  settings:
    width: 1280
    height: 720
    fps: 60
    timebase: '60'
    duration: 8s
    background: '#0b1020'
    color:
      palette:
        primary: '#38bdf8'
        accent: '#f59e0b'
        success: '#10b981'
assets:
  heading_font:
    type: font
    src: assets/DejaVuSans-Bold.ttf
    preload: true
compositions:
- id: animated_box
  name: Animated Box
  fps: 30
  timebase: '30'
  duration: 4s
  layers:
  - id: main
    order: 0
    objects:
    - id: box
      type: rect
      position:
      - 100px
      - 260px
      size:
      - 160px
      - 160px
      style:
        fill: $primary
      animations:
      - property: x
        from: 100
        to: 900
        start: 0s
        duration: 4s
        easing: linear
- id: badge_comp
  name: Badge Overlay
  fps: 24
  timebase: '24'
  duration: 3s
  layers:
  - id: fg
    order: 0
    objects:
    - id: badge_dot
      type: circle
      position:
      - 560px
      - 120px
      size:
      - 80px
      - 80px
      radius: 40px
      style:
        fill: $accent
- id: nested_sequence_comp
  name: Nested Composition With Embedded Timeline
  fps: 30
  timebase: '30'
  duration: 4s
  layers:
  - id: backdrop
    order: 0
    objects:
    - id: frame_bar
      type: rect
      position:
      - 80px
      - 80px
      size:
      - 1120px
      - 24px
      style:
        fill: $success
  timeline:
    id: nested_inner
    name: Nested Inner Timeline
    timebase: '30'
    duration: 4s
    tracks:
    - id: inner_track
      order: 0
      clips:
      - id: inner_box_clip
        composition: animated_box
        start: 0s
        duration: 4s
        speed: 1.0
- id: main_stage
  name: Main Stage
  duration: 8s
  layers:
  - id: title_layer
    order: 0
    objects:
    - id: title_text
      type: text
      text: MotionRust Timeline
      position:
      - 80px
      - 40px
      style:
        font: '@heading_font'
        font_size: 42
        color: '#f8fafc'
timelines:
- id: master_60fps
  name: Master 60fps Sequence
  timebase: '60'
  duration: 8s
  range:
    start: 0s
    end: 8s
  work_area:
    start: 1s
    end: 7s
  loop_mode: none
  markers:
  - id: intro_end
    name: Intro End
    time: 2s
    color: $primary
  - id: showcase_window
    name: Showcase Window
    time: 2s
    duration: 4s
    color: $accent
  events:
  - id: evt_start
    name: sequence_started
    time: 0s
    payload:
      scene: master
  - id: evt_mid
    name: midpoint_cue
    time: 4s
    payload:
      cue: reverse_and_remap
  tracks:
  - id: background_track
    name: Background
    order: 0
    clips:
    - id: title_clip
      composition: main_stage
      start: 0s
      end: 8s
      order: 0
  - id: action_track
    name: Action (Overlapping + Time Effects)
    order: 1
    clips:
    - id: forward_2x
      composition: animated_box
      start: 0s
      duration: 2s
      speed: 2.0
      order: 0
    - id: overlap_badge
      composition: badge_comp
      start: 1s
      duration: 2.5s
      loop_mode: ping_pong
      opacity: 0.9
      order: 1
    - id: remapped_nested
      composition: nested_sequence_comp
      start: 3s
      duration: 3s
      order: 2
      time_remap:
      - at: 0s
        source_time: 0s
        easing: ease-in-out
      - at: 1.5s
        source_time: 3.5s
        easing: linear
      - at: 3s
        source_time: 0.5s
    - id: freeze_and_reverse
      composition: animated_box
      start: 6s
      duration: 2s
      offset: 0.5s
      reverse: true
      freeze_ranges:
      - at: 0.5s
        duration: 0.5s
        source_time: 2.0s
      order: 3
- id: ntsc_preview
  name: Independent 29.97 NTSC Preview
  timebase: 30000/1001
  duration: 6s
  loop_mode: loop
  tracks:
  - id: ntsc_track
    order: 0
    clips:
    - id: master_ref
      timeline: master_60fps
      start: 0s
      duration: 6s
      offset: 1s
      speed: 1.0
"##;

use motionrust::timeline::{Timebase, TimelineEvaluator};

fn compile_inline(yaml: &str) -> motionrust::lang::CompiledProject {
    let out = compile_project_str(
        yaml,
        Path::new("test/video.yaml"),
        Path::new("."),
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("valid yaml");
    assert!(
        !out.report.has_errors(),
        "unexpected compiler errors:\n{}",
        out.report.format_all()
    );
    out.project.expect("compiled project")
}

#[test]
fn compiles_timeline_engine_example_strictly() {
    let out = compile_project_str(
        TIMELINE_ENGINE,
        Path::new("test/timeline-engine.yaml"),
        Path::new("."),
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("io/yaml ok");
    assert!(
        !out.report.has_errors(),
        "unexpected errors:\n{}",
        out.report.format_all()
    );
    let proj = out.project.expect("compiled project");
    assert_eq!(proj.timelines.len(), 2);
    assert_eq!(proj.default_timeline.as_deref(), Some("master_60fps"));

    let eval = TimelineEvaluator::new(&proj);
    let state = eval.evaluate_at(Some("master_60fps"), 1.5).expect("eval");
    assert!(state.in_range);
    assert!(state.in_work_area);
    assert!(state.active_clips.iter().any(|c| c.clip_id == "forward_2x"));
    assert!(state
        .active_clips
        .iter()
        .any(|c| c.clip_id == "overlap_badge"));
}

#[test]
fn evaluates_overlapping_clips_and_track_ordering_deterministically() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Overlap Test"
  settings:
    width: 800
    height: 600
    fps: 30
    duration: 5s
compositions:
  - id: comp_a
    layers:
      - id: l
        objects:
          - id: obj_a
            type: rect
            position: [10px, 10px]
            size: [50px, 50px]
  - id: comp_b
    layers:
      - id: l
        objects:
          - id: obj_b
            type: circle
            position: [20px, 20px]
            size: [40px, 40px]
timelines:
  - id: tl
    tracks:
      - id: top_track
        order: 2
        clips:
          - id: top_clip
            composition: comp_b
            start: 1s
            duration: 2s
      - id: base_track
        order: 1
        clips:
          - id: clip_early_high_order
            composition: comp_a
            start: 0s
            end: 3s
            order: 10
          - id: clip_overlap_low_order
            composition: comp_b
            start: 1s
            duration: 2s
            order: 1
"#;
    let proj = compile_inline(yaml);
    let eval = TimelineEvaluator::new(&proj);

    // At t = 1.5s, base_track has two overlapping clips sorted by clip.order:
    // clip_overlap_low_order (order 1) before clip_early_high_order (order 10),
    // followed by top_track's top_clip (track order 2).
    let state = eval.evaluate_at(Some("tl"), 1.5).expect("eval");
    let ids = TimelineEvaluator::active_clip_ids(&state);
    assert_eq!(
        ids,
        vec![
            "clip_overlap_low_order",
            "clip_early_high_order",
            "top_clip"
        ]
    );

    let base_track = &state.tracks[0];
    assert_eq!(base_track.track_id, "base_track");
    assert_eq!(base_track.active_clips.len(), 2);
    assert_eq!(base_track.active_clips[0].overlap_index, 0);
    assert_eq!(base_track.active_clips[0].overlap_count, 2);
    assert_eq!(base_track.active_clips[1].overlap_index, 1);
    assert_eq!(base_track.active_clips[1].overlap_count, 2);

    // Scene objects follow track order -> clip order
    let obj_ids: Vec<&str> = state.scene_objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(obj_ids, vec!["obj_b", "obj_a", "obj_b"]);
}

#[test]
fn evaluates_nested_compositions_and_independent_timelines() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Nested Test"
  settings:
    width: 1000
    height: 500
    fps: 60
    duration: 10s
compositions:
  - id: leaf_comp
    fps: 30
    duration: 4s
    layers:
      - id: l
        objects:
          - id: slider
            type: rect
            position: [0px, 0px]
            size: [10px, 10px]
            animations:
              - property: x
                from: 0
                to: 400
                start: 0s
                duration: 4s
                easing: linear
  - id: mid_comp
    fps: 30
    duration: 4s
    timeline:
      id: mid_tl
      timebase: "30"
      duration: 4s
      tracks:
        - id: t
          clips:
            - id: leaf_clip
              composition: leaf_comp
              start: 0s
              duration: 4s
              speed: 2.0
timelines:
  - id: outer_60
    timebase: "60"
    duration: 6s
    tracks:
      - id: main
        clips:
          - id: mid_clip
            composition: mid_comp
            start: 1s
            duration: 2s
            offset: 0.5s
  - id: alt_24
    timebase: "24"
    duration: 4s
    tracks:
      - id: alt
        clips:
          - id: leaf_direct
            composition: leaf_comp
            start: 0s
            duration: 4s
"#;
    let proj = compile_inline(yaml);
    let eval = TimelineEvaluator::new(&proj);

    // At outer_60 t = 1.5s:
    // mid_clip elapsed = 0.5s -> mid_comp source_time = 0.5 + 0.5 = 1.0s
    // inside mid_tl, leaf_clip runs at speed 2.0 -> leaf_comp source_time = 2.0s -> slider.x = 200.0
    let state = eval.evaluate_at(Some("outer_60"), 1.5).expect("eval");
    assert_eq!(state.timebase, Timebase::fps_60());
    assert_eq!(state.scene_objects.len(), 1);
    assert_eq!(state.scene_objects[0].id, "slider");
    assert!((state.scene_objects[0].position[0] - 200.0).abs() < 1e-3);
    assert_eq!(state.scene_objects[0].path, "mid_clip::leaf_clip::slider");

    // Independent second timeline at 24fps
    let alt_state = eval.evaluate_at(Some("alt_24"), 2.0).expect("eval alt");
    assert_eq!(alt_state.timebase, Timebase::fps_24());
    assert_eq!(alt_state.frame, 48);
    assert!((alt_state.scene_objects[0].position[0] - 200.0).abs() < 1e-3);
}

#[test]
fn detects_cyclic_timeline_references() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Cycle"
  settings:
    width: 100
    height: 100
    fps: 30
    duration: 2s
compositions:
  - id: c1
    layers: []
timelines:
  - id: tl_a
    tracks:
      - id: t
        clips:
          - id: c_ab
            timeline: tl_b
            start: 0s
            duration: 1s
  - id: tl_b
    tracks:
      - id: t
        clips:
          - id: c_ba
            timeline: tl_a
            start: 0s
            duration: 1s
"#;
    let out = compile_project_str(
        yaml,
        Path::new("test/video.yaml"),
        Path::new("."),
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("yaml");
    assert!(out.report.has_errors());
    assert!(out.report.diagnostics.iter().any(|d| d.code == "E070"));
}

#[test]
fn frame_boundaries_and_multi_fps_timebases_are_exact() {
    let tb30 = Timebase::fps_30();
    let tb24 = Timebase::fps_24();
    let ntsc = Timebase::parse_str("30000/1001").expect("ntsc");
    assert!((ntsc.fps() - 29.97002997).abs() < 1e-6);

    // Exact boundary: frame 3 at 30fps = 0.1s
    let t3 = tb30.frame_to_seconds(3);
    assert!((t3 - 0.1).abs() < 1e-12);
    assert_eq!(tb30.seconds_to_frame_floor(t3), 3);
    assert!(tb30.is_on_frame_boundary(t3));

    // Exact integer conversion 24fps frame 12 -> 30fps frame 15 (0.5s)
    assert_eq!(tb24.convert_frame(12, &tb30), 15);

    // Half-open clip boundary test: [0s, 1s) and [1s, 2s) at 30fps
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Boundary"
  settings:
    width: 100
    height: 100
    fps: 30
    duration: 2s
compositions:
  - id: c
    layers:
      - id: l
        objects:
          - id: r
            type: rect
            size: [10px, 10px]
timelines:
  - id: tl
    timebase: "30"
    tracks:
      - id: t
        clips:
          - id: first
            composition: c
            start: 0f
            end: 30f
          - id: second
            composition: c
            start: 30f
            end: 60f
"#;
    let proj = compile_inline(yaml);
    let eval = TimelineEvaluator::new(&proj);

    let f29 = eval.evaluate_frame(Some("tl"), 29).expect("f29");
    assert_eq!(TimelineEvaluator::active_clip_ids(&f29), vec!["first"]);

    let f30 = eval.evaluate_frame(Some("tl"), 30).expect("f30");
    assert_eq!(TimelineEvaluator::active_clip_ids(&f30), vec!["second"]);

    let f60 = eval.evaluate_frame(Some("tl"), 60).expect("f60");
    assert!(f60.active_clips.is_empty());
}

#[test]
fn evaluates_reverse_playback_and_negative_speed() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "Reverse"
  settings:
    width: 1000
    height: 100
    fps: 30
    duration: 4s
compositions:
  - id: motion
    duration: 4s
    layers:
      - id: l
        objects:
          - id: mover
            type: rect
            position: [0px, 0px]
            size: [20px, 20px]
            animations:
              - property: x
                from: 0
                to: 400
                start: 0s
                duration: 4s
                easing: linear
timelines:
  - id: tl
    tracks:
      - id: t
        clips:
          - id: rev_clip
            composition: motion
            start: 0s
            duration: 2s
            offset: 1s
            reverse: true
            order: 0
          - id: neg_speed_clip
            composition: motion
            start: 2s
            duration: 2s
            speed: -1.0
            order: 1
"#;
    let proj = compile_inline(yaml);
    let eval = TimelineEvaluator::new(&proj);

    // rev_clip plays [offset=1s .. 3s] in reverse over [0s .. 2s]:
    // at t=0.5s -> source_time = 3.0 - 0.5 = 2.5s -> x = 250.0
    let s1 = eval.evaluate_at(Some("tl"), 0.5).expect("s1");
    assert!(s1.active_clips[0].time_map.is_reversed);
    assert!((s1.active_clips[0].time_map.source_time_seconds - 2.5).abs() < 1e-6);
    assert!((s1.scene_objects[0].position[0] - 250.0).abs() < 1e-3);

    // neg_speed_clip plays [0s .. 2s] in reverse over [2s .. 4s]:
    // at t=2.5s (elapsed 0.5s) -> source_time = 2.0 - 0.5 = 1.5s -> x = 150.0
    let s2 = eval.evaluate_at(Some("tl"), 2.5).expect("s2");
    assert!(s2.active_clips[0].time_map.is_reversed);
    assert!((s2.active_clips[0].time_map.source_time_seconds - 1.5).abs() < 1e-6);
    assert!((s2.scene_objects[0].position[0] - 150.0).abs() < 1e-3);
}

#[test]
fn evaluates_time_remapping_freeze_frames_and_looping() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "RemapFreezeLoop"
  settings:
    width: 1000
    height: 100
    fps: 30
    duration: 10s
compositions:
  - id: anim
    duration: 4s
    layers:
      - id: l
        objects:
          - id: bar
            type: rect
            position: [0px, 0px]
            size: [10px, 10px]
            animations:
              - property: x
                from: 0
                to: 400
                start: 0s
                duration: 4s
                easing: linear
timelines:
  - id: tl
    tracks:
      - id: t
        clips:
          - id: remapped
            composition: anim
            start: 0s
            duration: 4s
            time_remap:
              - { at: 0s, source_time: 0s, easing: linear }
              - { at: 2s, source_time: 4s, easing: linear }
              - { at: 4s, source_time: 2s }
          - id: frozen
            composition: anim
            start: 4s
            duration: 2s
            freeze_frame: 1.5s
          - id: pingpong
            composition: anim
            start: 6s
            duration: 4s
            in_point: 0s
            out_point: 1s
            loop_mode: ping_pong
"#;
    let proj = compile_inline(yaml);
    let eval = TimelineEvaluator::new(&proj);

    // Time remap forward leg: t=1.0 -> source_time=2.0 -> x=200
    let r1 = eval.evaluate_at(Some("tl"), 1.0).expect("r1");
    assert!(r1.active_clips[0].time_map.is_time_remapped);
    assert!(!r1.active_clips[0].time_map.is_reversed);
    assert!((r1.scene_objects[0].position[0] - 200.0).abs() < 1e-3);

    // Time remap backward leg: t=3.0 -> source_time=3.0 (halfway 4s -> 2s), reversed
    let r2 = eval.evaluate_at(Some("tl"), 3.0).expect("r2");
    assert!(r2.active_clips[0].time_map.is_reversed);
    assert!((r2.scene_objects[0].position[0] - 300.0).abs() < 1e-3);

    // Freeze frame at t=5.5s -> always 1.5s -> x=150
    let fz = eval.evaluate_at(Some("tl"), 5.5).expect("fz");
    assert!(fz.active_clips[0].time_map.is_frozen);
    assert!((fz.scene_objects[0].position[0] - 150.0).abs() < 1e-3);

    // Ping-pong with 1s cycle at t=7.25s (elapsed 1.25s -> leg 1 reversed -> 0.75s)
    let pp = eval.evaluate_at(Some("tl"), 7.25).expect("pp");
    assert_eq!(pp.active_clips[0].time_map.loop_iteration, 1);
    assert!(pp.active_clips[0].time_map.is_reversed);
    assert!((pp.active_clips[0].time_map.source_time_seconds - 0.75).abs() < 1e-6);

    // Random-access determinism: evaluating t=3.0 directly == evaluating after other frames
    let r2_direct = TimelineEvaluator::new(&proj)
        .evaluate_at(Some("tl"), 3.0)
        .expect("r2_direct");
    assert_eq!(r2, r2_direct);
}

#[test]
fn supports_clip_trimming_splitting_joining_and_track_reordering() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "EditOps"
  settings:
    width: 100
    height: 100
    fps: 30
    duration: 6s
compositions:
  - id: c
    duration: 6s
    layers:
      - id: l
        objects:
          - id: r
            type: rect
            size: [10px, 10px]
timelines:
  - id: tl
    tracks:
      - id: t_low
        order: 0
        clips:
          - id: main_clip
            composition: c
            start: 0s
            duration: 4s
      - id: t_high
        order: 1
        clips: []
"#;
    let mut proj = compile_inline(yaml);
    let tl = &mut proj.timelines[0];

    // Trim head to 1s, tail to 3s -> offset shifts to 1s, duration = 2s
    tl.trim_clip("t_low", "main_clip", 1.0, 3.0).expect("trim");
    let (_, trimmed) = tl.find_clip("main_clip").expect("trimmed");
    assert!((trimmed.start_seconds - 1.0).abs() < 1e-9);
    assert!((trimmed.duration_seconds - 2.0).abs() < 1e-9);
    assert!((trimmed.offset_seconds - 1.0).abs() < 1e-9);

    // Split at 2s into left (1..2, offset 1) and right (2..3, offset 2)
    let (left, right) = tl
        .split_clip("t_low", "main_clip", 2.0, "left", "right")
        .expect("split");
    assert!((left.offset_seconds - 1.0).abs() < 1e-9);
    assert!((right.start_seconds - 2.0).abs() < 1e-9);
    assert!((right.offset_seconds - 2.0).abs() < 1e-9);

    // Join back together
    let joined = tl
        .join_clips("t_low", "left", "right", "rejoined")
        .expect("join");
    assert!((joined.start_seconds - 1.0).abs() < 1e-9);
    assert!((joined.duration_seconds - 2.0).abs() < 1e-9);
    assert!((joined.offset_seconds - 1.0).abs() < 1e-9);

    // Reorder t_high below t_low
    tl.reorder_track("t_high", -1).expect("reorder");
    assert_eq!(tl.tracks[0].id, "t_high");
    assert_eq!(tl.tracks[1].id, "t_low");
}

#[test]
fn evaluates_markers_events_ranges_and_work_areas() {
    let yaml = r#"
schema: motionrust/v2
project:
  name: "MarkersEvents"
  settings:
    width: 100
    height: 100
    fps: 30
    duration: 5s
compositions:
  - id: c
    layers: []
timelines:
  - id: tl
    duration: 5s
    range: { start: 0s, end: 5s }
    work_area: { start: 1s, end: 3s }
    markers:
      - id: m_point
        name: "Beat"
        time: 1.5s
      - id: m_range
        name: "Chorus"
        time: 1s
        duration: 2s
    events:
      - id: e1
        name: "cue_hit"
        time: 1.5s
        payload:
          intensity: 0.9
    tracks: []
"#;
    let proj = compile_inline(yaml);
    let eval = TimelineEvaluator::new(&proj);

    let s_before = eval.evaluate_at(Some("tl"), 0.5).expect("before");
    assert!(s_before.in_range);
    assert!(!s_before.in_work_area);
    assert!(s_before.active_markers.is_empty());
    assert!(s_before.active_events.is_empty());

    let s_hit = eval.evaluate_at(Some("tl"), 1.5).expect("hit");
    assert!(s_hit.in_range);
    assert!(s_hit.in_work_area);
    assert_eq!(s_hit.active_markers.len(), 2);
    assert_eq!(s_hit.active_events.len(), 1);
    assert_eq!(s_hit.active_events[0].name, "cue_hit");

    let work_frames = eval.evaluate_work_area_frames(Some("tl")).expect("work");
    assert_eq!(work_frames.len(), 60); // [1s, 3s) at 30fps = 60 frames
}
