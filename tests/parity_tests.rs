//! HyperFrames parity benchmark (M0): every `expected: pass` manifest entry
//! compiles, every `expected: gap` entry documents a genuinely missing
//! capability, and representative entries render non-blank frames.
//!
//! Full visual verification (snapshots + blank detection for every entry) lives
//! in `parity/harness.py` / `parity/run.sh`.

use std::path::{Path, PathBuf};

use motionrust::assets::AssetCache;
use motionrust::lang::{compile_project_file, CompileOptions};
use motionrust::render::render_composition_image;

fn parity_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("parity")
}

fn manifest() -> serde_json::Value {
    let text = std::fs::read_to_string(parity_root().join("parity.json")).expect("parity.json");
    serde_json::from_str(&text).expect("valid manifest JSON")
}

#[test]
fn manifest_covers_pass_and_gap_categories() {
    let m = manifest();
    let entries = m["entries"].as_array().expect("entries array");
    assert!(
        entries.len() >= 12,
        "expected >= 12 parity entries, got {}",
        entries.len()
    );
    let pass = entries.iter().filter(|e| e["expected"] == "pass").count();
    let gap = entries.iter().filter(|e| e["expected"] == "gap").count();
    assert!(pass >= 9, "expected >= 9 passing entries, got {pass}");
    assert!(gap >= 3, "expected >= 3 gap entries, got {gap}");
    let categories: std::collections::BTreeSet<String> = entries
        .iter()
        .map(|e| e["category"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(categories.len() >= 10, "categories: {categories:?}");
}

#[test]
fn all_pass_entries_compile() {
    let m = manifest();
    let entries = m["entries"].as_array().unwrap();
    let mut compiled = 0usize;
    for entry in entries {
        if entry["expected"] != "pass" {
            continue;
        }
        let id = entry["id"].as_str().unwrap();
        let project_path = parity_root().join(entry["project"].as_str().unwrap());
        let mut options = CompileOptions::default();
        if let Some(vars) = entry.get("vars").and_then(|v| v.as_object()) {
            for (k, v) in vars {
                if let Some(s) = v.as_str() {
                    options.variables.insert(k.clone(), s.to_string());
                } else {
                    options.variables.insert(k.clone(), v.to_string());
                }
            }
        }
        let out = compile_project_file(&project_path, options)
            .unwrap_or_else(|e| panic!("parity entry '{id}' failed to compile: {e}"));
        assert!(
            !out.report.has_errors() && out.project.is_some(),
            "parity entry '{id}' has compile errors:\n{}",
            out.report.format_all()
        );
        compiled += 1;
    }
    assert_eq!(
        compiled,
        entries.iter().filter(|e| e["expected"] == "pass").count()
    );
}

#[test]
fn gap_entries_document_missing_capabilities() {
    let m = manifest();
    for entry in m["entries"].as_array().unwrap() {
        if entry["expected"] != "gap" {
            continue;
        }
        let id = entry["id"].as_str().unwrap();
        let project_path = parity_root().join(entry["project"].as_str().unwrap());
        let fails = match compile_project_file(&project_path, CompileOptions::default()) {
            Ok(out) => out.report.has_errors() || out.project.is_none(),
            Err(_) => true,
        };
        assert!(
            fails,
            "parity gap entry '{id}' now compiles — move it to expected=pass in parity/parity.json"
        );
    }
}

fn render_comp_at(
    project: &motionrust::lang::CompiledProject,
    comp_id: &str,
    time: f64,
) -> image::RgbaImage {
    let comp = project.composition(Some(comp_id)).expect("composition");
    let mut cache = AssetCache::new();
    render_composition_image(comp, time, &mut cache).expect("render frame")
}

fn assert_non_blank(
    project: &motionrust::lang::CompiledProject,
    comp_id: &str,
    time: f64,
    bg: [u8; 3],
) {
    let img = render_comp_at(project, comp_id, time);
    let non_bg = img
        .pixels()
        .filter(|p| p.0[0] != bg[0] || p.0[1] != bg[1] || p.0[2] != bg[2])
        .count();
    let distinct: std::collections::BTreeSet<[u8; 3]> =
        img.pixels().map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    assert!(
        non_bg >= 500,
        "frame at t={time} is mostly blank ({non_bg} non-background pixels)"
    );
    assert!(
        distinct.len() >= 3,
        "frame at t={time} has too few distinct colors ({})",
        distinct.len()
    );
}

#[test]
fn representative_parity_projects_render_non_blank() {
    // A fast subset for debug test runs; the full snapshot matrix is verified
    // by `parity/run.sh` with a release build.
    let cases = [
        ("06-deck-slide", 1.4, [0x0b, 0x10, 0x20]),
        ("08-kinetic-type", 1.3, [0x05, 0x06, 0x0a]),
        ("02-explainer-kinetic", 2.0, [0x0b, 0x10, 0x20]),
    ];
    for (id, time, bg) in cases {
        let project_path = parity_root().join("projects").join(id).join("video.yaml");
        let out = compile_project_file(&project_path, CompileOptions::default()).unwrap();
        let project = out
            .project
            .unwrap_or_else(|| panic!("{id} did not compile"));
        let comp_id = if project.composition(Some("main")).is_some() {
            "main"
        } else {
            project.default_composition.as_str()
        };
        assert_non_blank(&project, comp_id, time, bg);
    }
}
