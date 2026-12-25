//! Guards the canonical full-schema sample:
//! * docs/full-schema-example.yaml stays byte-identical to the runnable copy
//! * examples/full-schema/video.yaml compiles under strict validation
//! * lint reports no errors (advisory layout warnings are allowed)
//! * the sample still covers the major schema sections

use std::path::{Path, PathBuf};

use motionrust::audit::lint_project;
use motionrust::lang::{compile_project_file, CompileOptions, ValidationMode};

fn engine_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn example_path() -> PathBuf {
    engine_root().join("examples/full-schema/video.yaml")
}

#[test]
fn docs_copy_matches_runnable_example() {
    let canonical = std::fs::read_to_string(example_path()).expect("read example");
    let docs = std::fs::read_to_string(engine_root().join("docs/full-schema-example.yaml"))
        .expect("read docs copy");
    let skill = std::fs::read_to_string(
        engine_root().join("skills/motionrust-video/references/full-schema-example.yaml"),
    )
    .expect("read skill copy");
    assert_eq!(
        canonical, docs,
        "docs/full-schema-example.yaml drifted from examples/full-schema/video.yaml"
    );
    assert_eq!(
        canonical, skill,
        "skill references/full-schema-example.yaml drifted from examples/full-schema/video.yaml"
    );
}

#[test]
fn full_schema_example_compiles_strictly_and_lints_clean() {
    let path = example_path();
    let out = compile_project_file(
        &path,
        CompileOptions {
            mode_override: Some(ValidationMode::Strict),
            ..Default::default()
        },
    )
    .expect("compile full-schema example");
    assert!(
        !out.report.has_errors(),
        "full-schema example has compile errors:\n{}",
        out.report.format_all()
    );
    let project = out.project.expect("compiled project");
    assert!(
        project.compositions.len() >= 8,
        "comps: {}",
        project.compositions.len()
    );
    assert!(
        project.timelines.len() >= 2,
        "timelines: {}",
        project.timelines.len()
    );
    assert!(
        project.assets.len() >= 10,
        "assets: {}",
        project.assets.len()
    );
    assert!(project.compositions.iter().any(|c| c.camera.is_some()));
    assert!(!project.variables.is_empty());

    let report = lint_project(&project, None, None);
    assert!(
        !report.has_errors(),
        "full-schema example lint errors:\n{}",
        motionrust::audit::format_findings(&report)
    );
}

#[test]
fn full_schema_example_source_covers_key_schema_sections() {
    let src = std::fs::read_to_string(example_path()).unwrap();
    for key in [
        "variables:",
        "includes:",
        "components:",
        "characters:",
        "physics:",
        "camera:",
        "projection: perspective",
        "type: mesh",
        "type: light",
        "audio_react:",
        "timelines:",
        "image_sequence",
        "sprite_states:",
        "text_reveal:",
        "text_path:",
        "modifiers:",
        "pattern:",
        "gradient:",
        "type: video",
        "type: audio",
        "type: data",
        "motion_blur",
        "displacement_map",
        "directional_fade",
        "freeze_ranges:",
        "time_remap:",
        "markers:",
        "events:",
    ] {
        assert!(
            src.contains(key),
            "full-schema example no longer mentions `{key}`"
        );
    }
    let _ = Path::new(".");
}
