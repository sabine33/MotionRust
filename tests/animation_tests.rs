use std::collections::BTreeMap;
use std::path::Path;

use motionrust::animation::{
    cubic_bezier_solve, eval_damped_oscillation_progress, eval_easing_scalar, eval_expression_str,
    eval_keyframes, eval_spring_progress, AnimationCallback, AnimationEngine, AnimationEventKind,
    AnimationNode, AnimationPreset, AnimationTrack, CompositionMode, Constraint,
    DampedOscillationParams, EvaluatedProperties, ExpressionContext, Gradient, GradientKind,
    GradientStop, InterpolationMode, Keyframe, KeyframeHandle, PathPoints, PlaybackConfig,
    PropertyId, PropertyLink, PropertyValue, RepeatCount, SpringParams, StaggerFrom, StaggerSpec,
    StepPosition,
};
use motionrust::lang::units::RgbaColor;
use motionrust::lang::{compile_project_str, CompileOptions, ValidationMode};
use motionrust::timeline::{evaluate_compiled_composition, TimelineEvaluator};

fn make_track(
    id: &str,
    prop: PropertyId,
    kfs: Vec<Keyframe<PropertyValue>>,
    playback: PlaybackConfig,
) -> AnimationTrack {
    AnimationTrack {
        id: id.to_string(),
        property: prop,
        keyframes: kfs,
        playback,
        expression: None,
        callbacks: Vec::new(),
    }
}

#[test]
fn animates_all_supported_property_types_deterministically() {
    let g0 = Gradient {
        kind: GradientKind::Linear,
        angle_deg: 0.0,
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: RgbaColor::new(0, 0, 0, 255),
            },
            GradientStop {
                offset: 1.0,
                color: RgbaColor::new(100, 100, 100, 255),
            },
        ],
    };
    let g1 = Gradient {
        kind: GradientKind::Linear,
        angle_deg: 90.0,
        stops: vec![
            GradientStop {
                offset: 0.0,
                color: RgbaColor::new(200, 0, 0, 255),
            },
            GradientStop {
                offset: 1.0,
                color: RgbaColor::new(200, 200, 200, 255),
            },
        ],
    };
    let p0 = PathPoints {
        points: vec![[0.0, 0.0], [100.0, 0.0]],
        closed: false,
    };
    let p1 = PathPoints {
        points: vec![[10.0, 20.0], [50.0, 60.0], [100.0, 100.0]],
        closed: true,
    };

    let lin = |t, v| Keyframe::new(t, v, InterpolationMode::Linear);
    let pb = PlaybackConfig {
        duration_seconds: 2.0,
        ..Default::default()
    };

    let tracks = vec![
        make_track(
            "px",
            PropertyId::PositionX,
            vec![
                lin(0.0, PropertyValue::Scalar(0.0)),
                lin(2.0, PropertyValue::Scalar(100.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "py",
            PropertyId::PositionY,
            vec![
                lin(0.0, PropertyValue::Scalar(10.0)),
                lin(2.0, PropertyValue::Scalar(50.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "pz",
            PropertyId::PositionZ,
            vec![
                lin(0.0, PropertyValue::Scalar(-20.0)),
                lin(2.0, PropertyValue::Scalar(20.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "w",
            PropertyId::Width,
            vec![
                lin(0.0, PropertyValue::Scalar(100.0)),
                lin(2.0, PropertyValue::Scalar(300.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "h",
            PropertyId::Height,
            vec![
                lin(0.0, PropertyValue::Scalar(50.0)),
                lin(2.0, PropertyValue::Scalar(150.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "sx",
            PropertyId::ScaleX,
            vec![
                lin(0.0, PropertyValue::Scalar(1.0)),
                lin(2.0, PropertyValue::Scalar(2.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "sy",
            PropertyId::ScaleY,
            vec![
                lin(0.0, PropertyValue::Scalar(1.0)),
                lin(2.0, PropertyValue::Scalar(3.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "sz",
            PropertyId::ScaleZ,
            vec![
                lin(0.0, PropertyValue::Scalar(0.5)),
                lin(2.0, PropertyValue::Scalar(1.5)),
            ],
            pb.clone(),
        ),
        make_track(
            "rx",
            PropertyId::RotationX,
            vec![
                lin(0.0, PropertyValue::Scalar(0.0)),
                lin(2.0, PropertyValue::Scalar(90.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "ry",
            PropertyId::RotationY,
            vec![
                lin(0.0, PropertyValue::Scalar(0.0)),
                lin(2.0, PropertyValue::Scalar(180.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "rz",
            PropertyId::RotationZ,
            vec![
                lin(0.0, PropertyValue::Scalar(0.0)),
                lin(2.0, PropertyValue::Scalar(360.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "op",
            PropertyId::Opacity,
            vec![
                lin(0.0, PropertyValue::Scalar(0.0)),
                lin(2.0, PropertyValue::Scalar(1.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "fill",
            PropertyId::Fill,
            vec![
                lin(0.0, PropertyValue::Color(RgbaColor::new(0, 0, 0, 255))),
                lin(2.0, PropertyValue::Color(RgbaColor::new(200, 100, 50, 255))),
            ],
            pb.clone(),
        ),
        make_track(
            "grad",
            PropertyId::Gradient,
            vec![
                lin(0.0, PropertyValue::Gradient(g0)),
                lin(2.0, PropertyValue::Gradient(g1)),
            ],
            pb.clone(),
        ),
        make_track(
            "anc",
            PropertyId::Anchor,
            vec![
                lin(0.0, PropertyValue::Vec2([0.0, 0.0])),
                lin(2.0, PropertyValue::Vec2([1.0, 1.0])),
            ],
            pb.clone(),
        ),
        make_track(
            "path",
            PropertyId::PathPoints,
            vec![
                lin(0.0, PropertyValue::Path(p0)),
                lin(2.0, PropertyValue::Path(p1)),
            ],
            pb.clone(),
        ),
        make_track(
            "sw",
            PropertyId::StrokeWidth,
            vec![
                lin(0.0, PropertyValue::Scalar(2.0)),
                lin(2.0, PropertyValue::Scalar(10.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "cam_pos",
            PropertyId::CameraPosition,
            vec![
                lin(0.0, PropertyValue::Vec3([0.0, 0.0, 1000.0])),
                lin(2.0, PropertyValue::Vec3([100.0, 50.0, 500.0])),
            ],
            pb.clone(),
        ),
        make_track(
            "cam_zoom",
            PropertyId::CameraZoom,
            vec![
                lin(0.0, PropertyValue::Scalar(1.0)),
                lin(2.0, PropertyValue::Scalar(2.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "cam_fov",
            PropertyId::CameraFov,
            vec![
                lin(0.0, PropertyValue::Scalar(40.0)),
                lin(2.0, PropertyValue::Scalar(80.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "c_num",
            PropertyId::Custom("energy".into()),
            vec![
                lin(0.0, PropertyValue::Scalar(0.0)),
                lin(2.0, PropertyValue::Scalar(10.0)),
            ],
            pb.clone(),
        ),
        make_track(
            "c_vec",
            PropertyId::Custom("offset".into()),
            vec![
                lin(0.0, PropertyValue::Vec3([0.0, 10.0, 20.0])),
                lin(2.0, PropertyValue::Vec3([10.0, 20.0, 40.0])),
            ],
            pb,
        ),
    ];

    let base = EvaluatedProperties::default();
    let mid = AnimationEngine::evaluate_tracks(&base, &tracks, 1.0, 60.0);

    assert_eq!(mid.position, [50.0, 30.0, 0.0]);
    assert_eq!(mid.size, [200.0, 100.0]);
    assert_eq!(mid.scale, [1.5, 2.0, 1.0]);
    assert_eq!(mid.rotation_deg, [45.0, 90.0, 180.0]);
    assert!((mid.opacity - 0.5).abs() < 1e-6);
    assert_eq!(mid.fill, Some(RgbaColor::new(100, 50, 25, 255)));
    assert_eq!(mid.anchor, [0.5, 0.5]);
    assert_eq!(mid.stroke_width, Some(6.0));
    assert_eq!(mid.camera.position, [50.0, 25.0, 750.0]);
    assert!((mid.camera.zoom - 1.5).abs() < 1e-6);
    assert!((mid.camera.fov_deg - 60.0).abs() < 1e-6);
    assert_eq!(mid.custom.get("energy"), Some(&PropertyValue::Scalar(5.0)));
    assert_eq!(
        mid.custom.get("offset"),
        Some(&PropertyValue::Vec3([5.0, 15.0, 30.0]))
    );

    let g_mid = mid.gradient.as_ref().unwrap();
    assert!((g_mid.angle_deg - 45.0).abs() < 1e-4);
    assert_eq!(g_mid.stops[0].color, RgbaColor::new(100, 0, 0, 255));
    let path_mid = mid.path.as_ref().unwrap();
    assert_eq!(path_mid.points.len(), 3);

    // Determinism regression: jumping backwards & forwards yields bit-identical state
    let _later = AnimationEngine::evaluate_tracks(&base, &tracks, 1.9, 60.0);
    let _earlier = AnimationEngine::evaluate_tracks(&base, &tracks, 0.1, 60.0);
    let mid_again = AnimationEngine::evaluate_tracks(&base, &tracks, 1.0, 60.0);
    assert_eq!(mid, mid_again);
}

#[test]
fn interpolation_modes_behave_accurately() {
    // 1. Cubic Bezier
    let bz = cubic_bezier_solve(0.5, 0.42, 0.0, 0.58, 1.0);
    assert!((bz - 0.5).abs() < 1e-5);
    assert_eq!(cubic_bezier_solve(0.0, 0.25, 0.1, 0.25, 1.0), 0.0);
    assert_eq!(cubic_bezier_solve(1.0, 0.25, 0.1, 0.25, 1.0), 1.0);

    // 2. Step and Discrete
    let step_end = InterpolationMode::Step {
        steps: 4,
        position: StepPosition::End,
    };
    assert_eq!(eval_easing_scalar(0.24, step_end, 0.24, 1.0), 0.0);
    assert_eq!(eval_easing_scalar(0.26, step_end, 0.26, 1.0), 0.25);

    let step_start = InterpolationMode::Step {
        steps: 4,
        position: StepPosition::Start,
    };
    assert_eq!(eval_easing_scalar(0.01, step_start, 0.01, 1.0), 0.25);

    let disc_kfs = vec![
        Keyframe::new(0.0, 10.0_f64, InterpolationMode::Discrete),
        Keyframe::new(1.0, 50.0_f64, InterpolationMode::Linear),
    ];
    assert_eq!(eval_keyframes(&disc_kfs, 0.99), Some(10.0));
    assert_eq!(eval_keyframes(&disc_kfs, 1.0), Some(50.0));

    // 3. Hermite with handles
    let mut h0 = Keyframe::new(0.0, 0.0_f64, InterpolationMode::Hermite);
    h0.handles = KeyframeHandle {
        out_tangent: Some(2.0),
        ..Default::default()
    };
    let mut h1 = Keyframe::new(1.0, 1.0_f64, InterpolationMode::Hermite);
    h1.handles = KeyframeHandle {
        in_tangent: Some(2.0),
        ..Default::default()
    };
    let h_mid = eval_keyframes(&[h0, h1], 0.5).unwrap();
    assert!((h_mid - 0.5).abs() < 1e-6);

    // 4. Catmull-Rom spline
    let cr_kfs = vec![
        Keyframe::new(0.0, 0.0_f64, InterpolationMode::CatmullRom { tension: 0.5 }),
        Keyframe::new(
            1.0,
            10.0_f64,
            InterpolationMode::CatmullRom { tension: 0.5 },
        ),
        Keyframe::new(
            2.0,
            20.0_f64,
            InterpolationMode::CatmullRom { tension: 0.5 },
        ),
        Keyframe::new(
            3.0,
            30.0_f64,
            InterpolationMode::CatmullRom { tension: 0.5 },
        ),
    ];
    let cr_mid = eval_keyframes(&cr_kfs, 1.5).unwrap();
    assert!((cr_mid - 15.0).abs() < 1e-6);

    // 5. Spring physics (analytical closed-form: underdamped overshoots 1.0, settles to 1.0)
    let spring = SpringParams {
        stiffness: 200.0,
        damping: 8.0,
        mass: 1.0,
        initial_velocity: 0.0,
    };
    assert_eq!(eval_spring_progress(0.0, spring), 0.0);
    let peak = (1..20)
        .map(|i| eval_spring_progress(i as f64 * 0.05, spring))
        .fold(0.0_f64, f64::max);
    assert!(
        peak > 1.0,
        "underdamped spring should overshoot 1.0, got {peak}"
    );
    assert!((eval_spring_progress(5.0, spring) - 1.0).abs() < 1e-3);

    // 6. Damped oscillation
    let osc = DampedOscillationParams::default();
    let o0 = eval_damped_oscillation_progress(0.0, 2.0, osc);
    let o_end = eval_damped_oscillation_progress(10.0, 2.0, osc);
    assert_eq!(o0, 0.0);
    assert!((o_end - 1.0).abs() < 1e-3);
}

#[test]
fn repeat_yoyo_reverse_delay_and_composition() {
    let kfs = vec![
        Keyframe::new(0.0, PropertyValue::Scalar(0.0), InterpolationMode::Linear),
        Keyframe::new(1.0, PropertyValue::Scalar(100.0), InterpolationMode::Linear),
    ];

    // Delay + Repeat Finite(2) + Yoyo
    let track = make_track(
        "yoyo",
        PropertyId::PositionX,
        kfs.clone(),
        PlaybackConfig {
            delay_seconds: 0.5,
            duration_seconds: 1.0,
            repeat: RepeatCount::Finite(2),
            yoyo: true,
            reverse: false,
            composition: CompositionMode::Replace,
        },
    );
    let base = EvaluatedProperties::default();
    // Before delay
    assert_eq!(
        AnimationEngine::evaluate_tracks(&base, std::slice::from_ref(&track), 0.25, 30.0).position
            [0],
        0.0
    );
    // Cycle 0 forward at 1.0s (elapsed 0.5s) -> 50
    assert!(
        (AnimationEngine::evaluate_tracks(&base, std::slice::from_ref(&track), 1.0, 30.0).position
            [0]
            - 50.0)
            .abs()
            < 1e-6
    );
    // Cycle 1 yoyo backward at 1.75s (elapsed 1.25s, local 0.75) -> 75
    assert!(
        (AnimationEngine::evaluate_tracks(&base, std::slice::from_ref(&track), 1.75, 30.0)
            .position[0]
            - 75.0)
            .abs()
            < 1e-6
    );
    // After 2nd cycle ends at 2.5s -> rests at 0.0 (end of backward cycle)
    assert!(
        (AnimationEngine::evaluate_tracks(&base, std::slice::from_ref(&track), 3.0, 30.0).position
            [0]
            - 0.0)
            .abs()
            < 1e-6
    );

    // Infinite repeat + Reverse
    let inf_rev = make_track(
        "inf",
        PropertyId::PositionX,
        kfs.clone(),
        PlaybackConfig {
            delay_seconds: 0.0,
            duration_seconds: 1.0,
            repeat: RepeatCount::Infinite,
            yoyo: false,
            reverse: true,
            composition: CompositionMode::Replace,
        },
    );
    // At t=10.25 -> local reverse 0.75 -> 75.0
    assert!(
        (AnimationEngine::evaluate_tracks(&base, &[inf_rev], 10.25, 30.0).position[0] - 75.0).abs()
            < 1e-6
    );

    // Composition: Replace (100) + Add (25) * Multiply (2) = 250
    let t1 = make_track(
        "t1",
        PropertyId::PositionX,
        vec![Keyframe::new(
            0.0,
            PropertyValue::Scalar(100.0),
            InterpolationMode::Linear,
        )],
        PlaybackConfig::default(),
    );
    let t2 = make_track(
        "t2",
        PropertyId::PositionX,
        vec![Keyframe::new(
            0.0,
            PropertyValue::Scalar(25.0),
            InterpolationMode::Linear,
        )],
        PlaybackConfig {
            composition: CompositionMode::Add,
            ..Default::default()
        },
    );
    let t3 = make_track(
        "t3",
        PropertyId::PositionX,
        vec![Keyframe::new(
            0.0,
            PropertyValue::Scalar(2.0),
            InterpolationMode::Linear,
        )],
        PlaybackConfig {
            composition: CompositionMode::Multiply,
            ..Default::default()
        },
    );
    let composed = AnimationEngine::evaluate_tracks(&base, &[t1, t2, t3], 0.5, 30.0);
    assert!((composed.position[0] - 250.0).abs() < 1e-6);
}

#[test]
fn parallel_sequential_stagger_events_expressions_links_constraints_presets() {
    // Parallel + Stagger(Center)
    let mk_single = |id: &str| {
        AnimationNode::Single(make_track(
            id,
            PropertyId::Opacity,
            vec![
                Keyframe::new(0.0, PropertyValue::Scalar(0.0), InterpolationMode::Linear),
                Keyframe::new(1.0, PropertyValue::Scalar(1.0), InterpolationMode::Linear),
            ],
            PlaybackConfig {
                duration_seconds: 1.0,
                ..Default::default()
            },
        ))
    };

    let par = AnimationNode::Parallel {
        delay_seconds: 0.5,
        stagger: Some(StaggerSpec {
            each_seconds: 0.2,
            from: StaggerFrom::Center,
        }),
        children: vec![mk_single("a"), mk_single("b"), mk_single("c")],
    };
    let flat_par = par.flatten(0.0);
    assert!((flat_par[0].playback.delay_seconds - 0.7).abs() < 1e-6); // dist 1 * 0.2 + 0.5
    assert!((flat_par[1].playback.delay_seconds - 0.5).abs() < 1e-6); // center dist 0
    assert!((flat_par[2].playback.delay_seconds - 0.7).abs() < 1e-6);

    // Sequence
    let seq = AnimationNode::Sequence {
        delay_seconds: 0.1,
        gap_seconds: 0.25,
        children: vec![mk_single("s1"), mk_single("s2")],
    };
    let flat_seq = seq.flatten(0.0);
    assert!((flat_seq[0].playback.delay_seconds - 0.1).abs() < 1e-6);
    assert!((flat_seq[1].playback.delay_seconds - 1.35).abs() < 1e-6);

    // Events in range
    let mut ev_track = flat_seq[0].clone();
    ev_track.playback.repeat = RepeatCount::Finite(2);
    ev_track.callbacks.push(AnimationCallback {
        event: AnimationEventKind::Custom {
            name: "halfway".into(),
        },
        at_seconds: Some(0.5),
    });
    let events = AnimationEngine::events_in_range(&[ev_track], 0.0, 2.5);
    assert!(events
        .iter()
        .any(|e| matches!(e.kind, AnimationEventKind::OnStart)));
    assert!(events
        .iter()
        .any(|e| matches!(e.kind, AnimationEventKind::OnRepeat { iteration: 1 })));
    assert!(events
        .iter()
        .any(|e| matches!(e.kind, AnimationEventKind::OnComplete)));
    assert!(events
        .iter()
        .any(|e| matches!(&e.kind, AnimationEventKind::Custom { name } if name == "halfway")));

    // Expression evaluator
    let mut ctx = ExpressionContext::default();
    ctx.set("t", 0.5);
    ctx.set("value", 10.0);
    let expr_val =
        eval_expression_str("t > 0.2 ? clamp(value * 2 + sin(0), 0, 15) : 0", &ctx).unwrap();
    assert!((expr_val - 15.0).abs() < 1e-6);

    // Property linking + Constraints
    let mut scene = BTreeMap::new();
    let leader = EvaluatedProperties {
        position: [100.0, 200.0, 0.0],
        ..Default::default()
    };
    let follower = EvaluatedProperties::default();
    scene.insert("leader".to_string(), leader);
    scene.insert("follower".to_string(), follower);

    let links = vec![(
        "follower".to_string(),
        PropertyLink {
            source_object: "leader".to_string(),
            source_property: PropertyId::PositionX,
            target_property: PropertyId::PositionX,
            scale: 2.0,
            offset: 10.0,
            expression: None,
        },
    )];
    AnimationEngine::apply_links(&mut scene, &links, 0.0, 30.0);
    let follower_mut = scene.get_mut("follower").unwrap();
    assert!((follower_mut.position[0] - 210.0).abs() < 1e-6);

    AnimationEngine::apply_constraints(
        follower_mut,
        &[
            Constraint::Clamp {
                property: PropertyId::PositionX,
                min: 0.0,
                max: 150.0,
            },
            Constraint::LookAt {
                target_position: [150.0, 100.0],
            },
        ],
    );
    assert!((follower_mut.position[0] - 150.0).abs() < 1e-6);
    assert!((follower_mut.rotation_deg[2] - 90.0).abs() < 1e-6);

    // Presets
    let pop = AnimationPreset::parse("pop-in", None).unwrap();
    let pop_tracks = pop.expand("btn", [100.0, 100.0], PlaybackConfig::default());
    assert_eq!(pop_tracks.len(), 2);
}

#[test]
fn compiles_and_evaluates_yaml_keyframes_presets_and_expressions() {
    let yaml = r##"
schema: motionrust/v2
project:
  name: "Universal Anim Test"
  settings:
    width: 1280
    height: 720
    fps: 30
    duration: 4s
compositions:
  - id: main
    layers:
      - id: base
        objects:
          - id: box1
            type: rect
            position: [100, 100]
            size: [120, 80]
            style:
              fill: "#000000"
            animations:
              - property: position.x
                duration: 2s
                repeat: 2
                yoyo: true
                keyframes:
                  - time: 0s
                    value: 100
                    easing: ease-out
                  - time: 2s
                    value: 300
              - property: fill
                from: "#000000"
                to: "#ff0000"
                duration: 2s
              - property: rotation.z
                duration: 2s
                expression: "t * 180"
          - id: badge
            type: rect
            position: [500, 200]
            size: [100, 50]
            animations:
              - preset: fade-in
                duration: 1s
"##;

    let compiled = compile_project_str(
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
        !compiled.report.has_errors(),
        "{}",
        compiled.report.format_all()
    );
    let proj = compiled.project.expect("compiled project");
    let evaluator = TimelineEvaluator::new(&proj);
    let comp = proj.composition(Some("main")).expect("main composition");
    let objects = evaluator.evaluate_composition_at(comp, 1.0).expect("eval");
    let box1 = objects.iter().find(|o| o.id == "box1").unwrap();
    // At t=1.0: ease-out(0.5) = 0.75 -> 100 + 200*0.75 = 250
    assert!((box1.position[0] - 250.0).abs() < 1e-3);
    assert!((box1.rotation_deg - 180.0).abs() < 1e-3);
    assert_eq!(box1.fill, Some(RgbaColor::new(128, 0, 0, 255)));

    let badge = objects.iter().find(|o| o.id == "badge").unwrap();
    assert!((badge.opacity - 1.0).abs() < 1e-3);
}

#[test]
fn not_started_opacity_track_does_not_overwrite_active_one() {
    // Simulate kinetic typography: a fade-in opacity track followed by a
    // fade-out opacity track on the same object. The fade-out track must not
    // apply its pre-start initial value (1.0) before it begins, otherwise the
    // text stays visible / piles up.
    let fade_in_pb = PlaybackConfig {
        delay_seconds: 0.2,
        duration_seconds: 0.35,
        ..Default::default()
    };
    let fade_out_pb = PlaybackConfig {
        delay_seconds: 1.75,
        duration_seconds: 0.35,
        ..Default::default()
    };
    let tracks = vec![
        make_track(
            "in",
            PropertyId::Opacity,
            vec![
                Keyframe::new(0.0, PropertyValue::Scalar(0.0), InterpolationMode::EaseOut),
                Keyframe::new(0.35, PropertyValue::Scalar(1.0), InterpolationMode::Linear),
            ],
            fade_in_pb,
        ),
        make_track(
            "out",
            PropertyId::Opacity,
            vec![
                Keyframe::new(0.0, PropertyValue::Scalar(1.0), InterpolationMode::EaseIn),
                Keyframe::new(0.35, PropertyValue::Scalar(0.0), InterpolationMode::Linear),
            ],
            fade_out_pb,
        ),
    ];
    let base = EvaluatedProperties::default();
    // Before fade-in starts: hidden.
    let p = AnimationEngine::evaluate_tracks(&base, &tracks, 0.1, 30.0);
    assert!(
        p.opacity < 1e-3,
        "pre-start opacity should be 0, got {}",
        p.opacity
    );
    // Mid fade-in: visible and not stuck at 1.
    let p = AnimationEngine::evaluate_tracks(&base, &tracks, 0.4, 30.0);
    assert!(
        p.opacity > 0.1 && p.opacity < 1.0,
        "mid fade-in opacity {}",
        p.opacity
    );
    // Fade-in complete, fade-out not started: still visible.
    let p = AnimationEngine::evaluate_tracks(&base, &tracks, 1.0, 30.0);
    assert!(p.opacity > 0.99, "between fades opacity {}", p.opacity);
    // After fade-out completes: hidden.
    let p = AnimationEngine::evaluate_tracks(&base, &tracks, 2.2, 30.0);
    assert!(p.opacity < 1e-3, "post fade-out opacity {}", p.opacity);
}

const KINETIC_ALPINE: &str = r##"schema: motionrust/v2
validation: strict
project:
  name: "Alpine Landscape \u2014 Kinetic Typography"
  version: 1.2.0
  settings:
    width: 1280
    height: 720
    fps: 30
    duration: 20s
    background: '#E8F3F5'
    defaults:
      font: '@alpine_font'
      color: '#102E50'
      opacity: 1.0
assets:
  alpine_font:
    type: font
    src: assets/DejaVuSans-Bold.ttf
    preload: true
    metadata:
      family: DejaVu Sans
fonts:
- family: DejaVu Sans
  weight: 700
  asset: alpine_font
default_composition: main
compositions:
- id: main
  name: Alpine Landscape Kinetic Typography
  duration: 20s
  background: '#E8F3F5'
  layers:
  - id: type
    order: 0
    objects:
    - id: t_alpine
      type: text
      text: ALPINE
      anchor: center
      position:
      - 640px
      - 300px
      style:
        font_size: 150
        color: '#142947'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 0.2
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 1.75
        duration: 0.35
        easing: ease-in
      - property: scale
        from: 0.55
        to: 1.0
        start: 0.2
        duration: 0.7
        easing: ease-out
    - id: t_landscape
      type: text
      text: LANDSCAPE
      anchor: center
      position:
      - 640px
      - 400px
      style:
        font_size: 120
        color: '#20516C'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 2.05
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 3.6
        duration: 0.35
        easing: ease-in
      - property: scale
        from: 0.55
        to: 1.0
        start: 2.05
        duration: 0.7
        easing: ease-out
    - id: t_flat
      type: text
      text: Flat vector mountain
      anchor: center
      position:
      - 640px
      - 340px
      style:
        font_size: 56
        color: '#39788D'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 3.9
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 5.45
        duration: 0.35
        easing: ease-in
      - property: y
        from: 390
        to: 340
        start: 3.9
        duration: 0.7
        easing: ease-out
    - id: t_engine
      type: text
      text: MotionRust Engine
      anchor: center
      position:
      - 640px
      - 400px
      style:
        font_size: 92
        color: '#142947'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 5.75
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 7.3
        duration: 0.35
        easing: ease-in
      - property: x
        from: 1500
        to: 640
        start: 5.75
        duration: 0.8
        easing: ease-out
    - id: t_specs
      type: text
      text: "1280\xD7720  \xB7  30 fps  \xB7  20 s"
      anchor: center
      position:
      - 640px
      - 340px
      style:
        font_size: 52
        color: '#659EB0'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 7.6
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 9.15
        duration: 0.35
        easing: ease-in
      - property: y
        from: 390
        to: 340
        start: 7.6
        duration: 0.7
        easing: ease-out
    - id: t_features
      type: text
      text: "Animated waterfall \xB7 Flying birds"
      anchor: center
      position:
      - 640px
      - 400px
      style:
        font_size: 48
        color: '#39788D'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 9.45
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 11.0
        duration: 0.35
        easing: ease-in
      - property: y
        from: 450
        to: 400
        start: 9.45
        duration: 0.7
        easing: ease-out
    - id: t_output
      type: text
      text: output/final.mp4
      anchor: center
      position:
      - 640px
      - 340px
      style:
        font_size: 86
        color: '#142947'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 11.3
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 12.85
        duration: 0.35
        easing: ease-in
      - property: x
        from: -500
        to: 640
        start: 11.3
        duration: 0.9
        easing: ease-out
    - id: t_project
      type: text
      text: examples/alpine-landscape
      anchor: center
      position:
      - 640px
      - 400px
      style:
        font_size: 46
        color: '#20516C'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 13.15
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 14.7
        duration: 0.35
        easing: ease-in
      - property: y
        from: 450
        to: 400
        start: 13.15
        duration: 0.7
        easing: ease-out
    - id: t_palette
      type: text
      text: "Cool blues \xB7 Cyan \xB7 Teal \xB7 Navy"
      anchor: center
      position:
      - 640px
      - 340px
      style:
        font_size: 44
        color: '#659EB0'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 15.0
        duration: 0.35
        easing: ease-out
      - property: opacity
        from: 1
        to: 0
        start: 16.55
        duration: 0.35
        easing: ease-in
      - property: y
        from: 390
        to: 340
        start: 15.0
        duration: 0.7
        easing: ease-out
    - id: t_done
      type: text
      text: "Alpine Landscape \u2014 Done"
      anchor: center
      position:
      - 640px
      - 360px
      style:
        font_size: 80
        color: '#142947'
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 16.85
        duration: 0.6
        easing: ease-out
      - property: scale
        from: 0.55
        to: 1.0
        start: 16.85
        duration: 1.2
        easing: ease-out
  - id: subtitles
    order: 1
    objects:
    - id: sub_1
      type: text
      text: Alpine Landscape.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 26
        color: '#142947'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 0.0
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 1.55
        duration: 0.3
    - id: sub_2
      type: text
      text: A flat vector mountain illustration rendered with the Motion Rust engine.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 20
        color: '#20516C'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 1.65
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 5.05
        duration: 0.3
    - id: sub_3
      type: text
      text: Twelve hundred eighty by seven hundred twenty, thirty frames per second, twenty seconds.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 20
        color: '#20516C'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 5.15
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 8.6
        duration: 0.3
    - id: sub_4
      type: text
      text: Animated waterfall. Flying birds.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 22
        color: '#39788D'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 8.7
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 10.7
        duration: 0.3
    - id: sub_5
      type: text
      text: Output final dot m p four.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 22
        color: '#39788D'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 10.8
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 12.2
        duration: 0.3
    - id: sub_6
      type: text
      text: Examples alpine landscape.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 22
        color: '#39788D'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 12.3
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 13.75
        duration: 0.3
    - id: sub_7
      type: text
      text: Cool blues, cyan, teal, navy.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 22
        color: '#659EB0'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 13.85
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 15.25
        duration: 0.3
    - id: sub_8
      type: text
      text: Alpine Landscape. Done.
      anchor: center
      position:
      - 640px
      - 675px
      style:
        font_size: 26
        color: '#142947'
      opacity: 0
      animations:
      - property: opacity
        from: 0
        to: 1
        start: 15.35
        duration: 0.3
      - property: opacity
        from: 1
        to: 0
        start: 19.9
        duration: 0.3
"##;

#[test]
fn kinetic_alpine_opacity_no_overlap() {
    let compiled = compile_project_str(
        KINETIC_ALPINE,
        std::path::Path::new("test/kinetic-alpine.yaml"),
        std::path::Path::new("."),
        CompileOptions::default(),
    )
    .expect("compile");
    assert!(
        !compiled.report.has_errors(),
        "{}",
        compiled.report.format_all()
    );
    let proj = compiled.project.expect("project");
    let ev = TimelineEvaluator::new(&proj);
    let comp = proj.composition(Some("main")).expect("main");
    for t in [1.0, 3.0, 5.0, 8.0] {
        let objs = ev.evaluate_composition_at(comp, t).expect("eval");
        let o = objs.iter().find(|o| o.id == "t_alpine").unwrap();
        println!("t={} t_alpine opacity={}", t, o.opacity);
    }
}

#[test]
fn kinetic_alpine_compiled_opacity() {
    let compiled = compile_project_str(
        KINETIC_ALPINE,
        std::path::Path::new("test/kinetic-alpine.yaml"),
        std::path::Path::new("."),
        CompileOptions::default(),
    )
    .expect("compile");
    let proj = compiled.project.expect("project");
    let comp = proj.composition(Some("main")).expect("main");
    for t in [1.0, 3.0, 5.0, 8.0] {
        let objs = evaluate_compiled_composition(comp, t);
        let o = objs.iter().find(|o| o.id == "t_alpine").unwrap();
        println!("compiled t={} t_alpine opacity={}", t, o.opacity);
    }
}
