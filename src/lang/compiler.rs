use anyhow::{Context, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::ast::*;
use super::diagnostics::{Diagnostic, DiagnosticLocation, DiagnosticReport, ValidationMode};
use super::ir::*;
use super::units::{AnchorPoint, Coord2, OpacityValue, RgbaColor};
use super::{is_supported_schema, SCHEMA};
use crate::animation::{
    eval_expression_str, AnimationPreset, AnimationTrack, AudioChannels, CompositionMode,
    ExpressionContext, InterpolationMode, Keyframe, PlaybackConfig, PropertyId, PropertyValue,
    RepeatCount,
};
use crate::character::CharacterLibrary;
use crate::compositing::{
    AnimatedEffect, AutomationKeyframe, Effect, EffectAutomation, EffectChain,
};
use crate::graphics::paint::{LineCap, LineJoin, Paint, PaintStop, Spread, StrokePaint};
use crate::graphics::path::Path as GPath;
use crate::physics::PhysicsScene;
use crate::timeline::{
    ClipSource, CompiledClip, CompiledMarker, CompiledTimeline, CompiledTimelineEvent,
    CompiledTrack, FreezeRange, LoopMode, RemapEasing, TimeRange, TimeRemapKeyframe, Timebase,
};

#[derive(Debug, Clone, Default)]
pub struct CompileOptions {
    pub mode_override: Option<ValidationMode>,
    /// Project variable overrides (CLI `--var name=value` or batch row keys).
    /// Merged over the defaults declared under top-level `variables:`.
    pub variables: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct CompileOutput {
    pub project: Option<CompiledProject>,
    pub report: DiagnosticReport,
}

pub fn compile_project_file(path: &Path, options: CompileOptions) -> Result<CompileOutput> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    compile_project_str(&text, path, base_dir, options)
}

/// Merge other MotionScript project files into this one. `project.includes`
/// lists paths (relative to this project file) whose assets, fonts,
/// components, compositions and timelines are folded into the compiling
/// project so a scene can be built from categorized sub-files.
fn resolve_includes(
    source: &str,
    ast: &ProjectAst,
    project_path: &Path,
    report: &mut DiagnosticReport,
) -> Result<String> {
    let base_dir = project_path.parent().unwrap_or_else(|| Path::new("."));
    let ext = project_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("yaml");
    let mut merged: serde_yaml::Value = match ext {
        "json" | "JSON" => serde_json::from_str(source)
            .with_context(|| format!("parsing {}", project_path.display()))?,
        _ => serde_yaml::from_str(source)
            .with_context(|| format!("parsing {}", project_path.display()))?,
    };
    if let serde_yaml::Value::Mapping(m) = &mut merged {
        m.remove("includes");
    }

    let mut seen_asset_ids: HashSet<String> = HashSet::new();
    let mut seen_comp_ids: HashSet<String> = HashSet::new();
    let mut seen_tl_ids: HashSet<String> = HashSet::new();

    for inc in &ast.includes {
        let inc_path = base_dir.join(&inc.path);
        let text = fs::read_to_string(&inc_path)
            .with_context(|| format!("reading include {}", inc_path.display()))?;
        let inc_ext = inc_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("yaml");
        let mut inc_value: serde_yaml::Value = match inc_ext {
            "json" | "JSON" => serde_json::from_str(&text)
                .with_context(|| format!("parsing include {}", inc_path.display()))?,
            _ => serde_yaml::from_str(&text)
                .with_context(|| format!("parsing include {}", inc_path.display()))?,
        };
        if let Some(schema) = inc_value.get("schema").and_then(|v| v.as_str()) {
            if !is_supported_schema(schema) {
                report.push(
                    Diagnostic::error(
                        "E100",
                        format!(
                            "include '{}' declares unsupported schema '{}'; expected {}",
                            inc.path,
                            schema.trim(),
                            SCHEMA
                        ),
                        DiagnosticLocation::default()
                            .with_file(project_path)
                            .with_property("project.includes"),
                    )
                    .with_hint(format!("Set `schema: {SCHEMA}` in the included file.")),
                );
                continue;
            }
        }
        absolutize_src_paths(&mut inc_value, &inc_path);
        if let serde_yaml::Value::Mapping(im) = &inc_value {
            if let Some(assets) = im.get("assets") {
                note_duplicate_map_keys(assets, &mut seen_asset_ids, report, &inc_path, "assets");
            }
            if let Some(items) = im.get("compositions") {
                note_duplicate_ids(items, &mut seen_comp_ids, report, &inc_path, "compositions");
            }
            if let Some(items) = im.get("timelines") {
                note_duplicate_ids(items, &mut seen_tl_ids, report, &inc_path, "timelines");
            }
        }
        merge_into(&mut merged, &inc_value, &inc_path, report);
    }

    Ok(serde_yaml::to_string(&merged)?)
}

/// Rewrite relative `src` paths inside an included file so they resolve
/// against the included file's own directory rather than the main project.
fn absolutize_src_paths(value: &mut serde_yaml::Value, inc_dir: &Path) {
    match value {
        serde_yaml::Value::Mapping(m) => {
            if let Some(serde_yaml::Value::String(s)) = m.get("src") {
                let only_ref = s.starts_with('@')
                    || s.starts_with("http://")
                    || s.starts_with("https://")
                    || Path::new(s).is_absolute();
                if !only_ref {
                    if let Ok(abs) = inc_dir.join(s).canonicalize() {
                        if let Some(serde_yaml::Value::String(dst)) = m.get_mut("src") {
                            *dst = abs.to_string_lossy().into_owned();
                        }
                    }
                }
            }
            for v in m.values_mut() {
                absolutize_src_paths(v, inc_dir);
            }
        }
        serde_yaml::Value::Sequence(seq) => {
            for v in seq.iter_mut() {
                absolutize_src_paths(v, inc_dir);
            }
        }
        _ => {}
    }
}

/// Merge `include` into `merged`. Only `assets`, `fonts`, `components`,
/// `compositions` and `timelines` are combined; everything else keeps the
/// main project's value (the main project wins map-key conflicts).
fn merge_into(
    merged: &mut serde_yaml::Value,
    include: &serde_yaml::Value,
    inc_path: &Path,
    report: &mut DiagnosticReport,
) {
    let Some(im) = include.as_mapping() else {
        return;
    };
    let Some(mm) = merged.as_mapping_mut() else {
        *merged = include.clone();
        return;
    };
    for (key, value) in im {
        let Some(key_str) = key.as_str() else {
            continue;
        };
        match key_str {
            "assets" | "fonts" | "components" | "compositions" | "timelines" => {
                if !mm.contains_key(key_str) {
                    // Main project does not define this section: take the
                    // include's value wholesale.
                    mm.insert(
                        serde_yaml::Value::String(key_str.to_string()),
                        value.clone(),
                    );
                    continue;
                }
                match (mm.get_mut(key_str), value) {
                    (
                        Some(serde_yaml::Value::Mapping(main_map)),
                        serde_yaml::Value::Mapping(inc_map),
                    ) => {
                        for (k, v) in inc_map.iter() {
                            if main_map.contains_key(k) {
                                report.push(Diagnostic::warning(
                                    "E101",
                                    format!(
                                        "include redefines '{key_str}.{}'; main project definition wins",
                                        k.as_str().unwrap_or_default()
                                    ),
                                    DiagnosticLocation::default()
                                        .with_file(inc_path)
                                        .with_property(key_str),
                                ));
                            } else {
                                main_map.insert(k.clone(), v.clone());
                            }
                        }
                    }
                    (
                        Some(serde_yaml::Value::Sequence(main_seq)),
                        serde_yaml::Value::Sequence(inc_seq),
                    ) => {
                        main_seq.extend(inc_seq.iter().cloned());
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Warn when an included map (assets) redefines an id the main project owns.
fn note_duplicate_map_keys(
    value: &serde_yaml::Value,
    seen: &mut HashSet<String>,
    report: &mut DiagnosticReport,
    inc_path: &Path,
    section: &str,
) {
    let serde_yaml::Value::Mapping(m) = value else {
        return;
    };
    for k in m.keys() {
        let Some(id) = k.as_str() else {
            continue;
        };
        if !seen.insert(id.to_string()) {
            report.push(Diagnostic::warning(
                "E101",
                format!("duplicate {section} id '{id}' across included files"),
                DiagnosticLocation::default()
                    .with_file(inc_path)
                    .with_property(section),
            ));
        }
    }
}

/// Warn when included sequences (compositions/timelines) reuse an id.
fn note_duplicate_ids(
    value: &serde_yaml::Value,
    seen: &mut HashSet<String>,
    report: &mut DiagnosticReport,
    inc_path: &Path,
    section: &str,
) {
    let serde_yaml::Value::Sequence(seq) = value else {
        return;
    };
    for item in seq {
        let Some(id) = item
            .as_mapping()
            .and_then(|m| m.get("id"))
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        if !seen.insert(id.to_string()) {
            report.push(Diagnostic::warning(
                "E101",
                format!("duplicate {section} id '{id}' across included files"),
                DiagnosticLocation::default()
                    .with_file(inc_path)
                    .with_property(section),
            ));
        }
    }
}

pub fn compile_project_str(
    source: &str,
    project_path: &Path,
    base_dir: &Path,
    options: CompileOptions,
) -> Result<CompileOutput> {
    let ext = project_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("yaml");
    let mut source_owned = source.to_string();
    let mut source: &str = &source_owned;
    let mut report = DiagnosticReport::default();
    // Resolve `project.includes`: other MotionScript files whose assets,
    // fonts, components, compositions and timelines are merged into this one.
    for _ in 0..8 {
        let ast: ProjectAst = match ext {
            "json" | "JSON" => serde_json::from_str(source)
                .with_context(|| format!("parsing {}", project_path.display()))?,
            _ => serde_yaml::from_str(source)
                .with_context(|| format!("parsing {}", project_path.display()))?,
        };
        if ast.includes.is_empty() {
            break;
        }
        source_owned = resolve_includes(source, &ast, project_path, &mut report)?;
        source = &source_owned;
    }
    // Resolve top-level `variables:` defaults + overrides and substitute
    // `${name}` placeholders throughout the merged document.
    let (resolved_source, resolved_variables) =
        resolve_project_variables(source, ext, project_path, &options.variables, &mut report)?;
    source_owned = resolved_source;
    source = &source_owned;

    let ast: ProjectAst = match ext {
        "json" | "JSON" => serde_json::from_str(source)
            .with_context(|| format!("parsing {}", project_path.display()))?,
        _ => serde_yaml::from_str(source)
            .with_context(|| format!("parsing {}", project_path.display()))?,
    };

    let mode = resolve_validation_mode(
        ast.validation.as_deref(),
        options.mode_override,
        project_path,
        &mut report,
    );

    if !is_supported_schema(&ast.schema) {
        report.push(
            Diagnostic::error(
                "E001",
                format!(
                    "unsupported schema '{}'; supported schema: {}",
                    ast.schema.trim(),
                    SCHEMA
                ),
                DiagnosticLocation::default()
                    .with_file(project_path)
                    .with_property("schema"),
            )
            .with_hint(format!("Set `schema: {SCHEMA}`.")),
        );
        return Ok(CompileOutput {
            project: None,
            report,
        });
    }

    check_extra_fields(
        &ast.extra,
        mode,
        DiagnosticLocation::default().with_file(project_path),
        &mut report,
    );
    check_extra_fields(
        &ast.project.extra,
        mode,
        DiagnosticLocation::default()
            .with_file(project_path)
            .with_property("project"),
        &mut report,
    );
    check_extra_fields(
        &ast.project.settings.extra,
        mode,
        DiagnosticLocation::default()
            .with_file(project_path)
            .with_property("project.settings"),
        &mut report,
    );

    if ast.project.name.trim().is_empty() {
        report.push(Diagnostic::error(
            "E003",
            "project.name must not be empty",
            DiagnosticLocation::default()
                .with_file(project_path)
                .with_property("project.name"),
        ));
    }

    let settings = compile_settings(&ast.project.settings, project_path, mode, &mut report);

    let project_assets =
        compile_assets(&ast.assets, base_dir, project_path, None, mode, &mut report);

    let project_components =
        collect_components(&ast.components, project_path, None, mode, &mut report);

    let character_library = match ast.characters.clone() {
        Some(value) => match serde_yaml::from_value::<CharacterLibrary>(value) {
            Ok(mut library) => {
                if let Err(error) = library.validate() {
                    report.push(Diagnostic::error(
                        "E071",
                        format!("invalid character library: {error}"),
                        DiagnosticLocation::default()
                            .with_file(project_path)
                            .with_property("characters"),
                    ));
                }
                // Mesh textures and lip-sync audio resolve against the
                // project directory, matching how assets are resolved.
                library.base_dir = Some(base_dir.to_path_buf());
                for rig in &mut library.rigs {
                    if let Some(sprite) = &mut rig.sprite {
                        let path = base_dir.join(&sprite.src);
                        sprite.src = path.to_string_lossy().into_owned();
                    }
                }
                library
            }
            Err(error) => {
                report.push(Diagnostic::error(
                    "E071",
                    format!("invalid characters schema: {error}"),
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_property("characters"),
                ));
                CharacterLibrary::default()
            }
        },
        None => CharacterLibrary::default(),
    };
    let physics_scene = match ast.physics.clone() {
        Some(value) => match serde_yaml::from_value::<PhysicsScene>(value) {
            Ok(scene) => {
                if let Err(error) = scene.validate() {
                    report.push(Diagnostic::error(
                        "E072",
                        format!("invalid physics scene: {error}"),
                        DiagnosticLocation::default()
                            .with_file(project_path)
                            .with_property("physics"),
                    ));
                }
                scene
            }
            Err(error) => {
                report.push(Diagnostic::error(
                    "E072",
                    format!("invalid physics schema: {error}"),
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_property("physics"),
                ));
                PhysicsScene::default()
            }
        },
        None => PhysicsScene::default(),
    };

    let project_fonts = compile_font_registry(
        &ast.fonts,
        &project_assets,
        base_dir,
        base_dir,
        project_path,
        None,
        mode,
        &mut report,
    );

    if ast.compositions.is_empty() {
        report.push(
            Diagnostic::error(
                "E010",
                "at least one composition is required",
                DiagnosticLocation::default()
                    .with_file(project_path)
                    .with_property("compositions"),
            )
            .with_hint("Add at least one entry under `compositions:`."),
        );
    }

    let mut seen_comp_ids = HashSet::new();
    let mut compiled_comps = Vec::new();
    let mut embedded_timelines: Vec<(usize, PathBuf, TimelineAst)> = Vec::new();

    for comp_ref in &ast.compositions {
        let comp_id = match comp_ref {
            CompositionRefAst::External(ext) => ext.id.clone(),
            CompositionRefAst::Inline(inl) => inl.id.clone(),
        };

        if !seen_comp_ids.insert(comp_id.clone()) {
            report.push(Diagnostic::error(
                "E011",
                format!("duplicate composition id '{comp_id}'"),
                DiagnosticLocation::default()
                    .with_file(project_path)
                    .with_composition(&comp_id),
            ));
            continue;
        }

        match comp_ref {
            CompositionRefAst::External(ext) => {
                check_extra_fields(
                    &ext.extra,
                    mode,
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_composition(&ext.id),
                    &mut report,
                );
                let comp_path = base_dir.join(&ext.file);
                let comp_text = match fs::read_to_string(&comp_path) {
                    Ok(t) => t,
                    Err(e) => {
                        report.push(
                            Diagnostic::error(
                                "E013",
                                format!(
                                    "failed to read composition file '{}': {e}",
                                    comp_path.display()
                                ),
                                DiagnosticLocation::default()
                                    .with_file(project_path)
                                    .with_composition(&ext.id)
                                    .with_property("file"),
                            )
                            .with_hint("Verify the `file` path relative to the project file."),
                        );
                        continue;
                    }
                };

                let comp_ast: CompositionFileAst = match serde_yaml::from_str(&comp_text) {
                    Ok(c) => c,
                    Err(e) => {
                        report.push(Diagnostic::error(
                            "E014",
                            format!("failed to parse composition '{}': {e}", comp_path.display()),
                            DiagnosticLocation::default()
                                .with_file(&comp_path)
                                .with_composition(&ext.id),
                        ));
                        continue;
                    }
                };

                if comp_ast.composition.id != ext.id {
                    report.push(Diagnostic::error(
                        "E015",
                        format!(
                            "composition id mismatch: project declares '{}', but file has '{}'",
                            ext.id, comp_ast.composition.id
                        ),
                        DiagnosticLocation::default()
                            .with_file(&comp_path)
                            .with_composition(&ext.id)
                            .with_property("composition.id"),
                    ));
                }
                if let Some(schema) = comp_ast.schema.as_deref() {
                    if !is_supported_schema(schema) {
                        report.push(
                            Diagnostic::error(
                                "E001",
                                format!(
                                    "unsupported schema '{}'; supported schema: {}",
                                    schema.trim(),
                                    SCHEMA
                                ),
                                DiagnosticLocation::default()
                                    .with_file(&comp_path)
                                    .with_composition(&ext.id)
                                    .with_property("schema"),
                            )
                            .with_hint(format!("Set `schema: {SCHEMA}`.")),
                        );
                    }
                }

                check_extra_fields(
                    &comp_ast.extra,
                    mode,
                    DiagnosticLocation::default()
                        .with_file(&comp_path)
                        .with_composition(&ext.id),
                    &mut report,
                );

                let comp_dir = comp_path.parent().unwrap_or(base_dir);
                let compiled = compile_composition(
                    &comp_ast.composition,
                    &comp_ast.assets,
                    &comp_ast.components,
                    &comp_ast.layers,
                    &settings,
                    &ast.project.settings.defaults,
                    &project_assets,
                    &project_components,
                    &project_fonts,
                    &comp_ast.fonts,
                    base_dir,
                    comp_dir,
                    &comp_path,
                    mode,
                    &mut report,
                );
                let idx = compiled_comps.len();
                compiled_comps.push(compiled);
                if let Some(tl) = comp_ast.timeline {
                    embedded_timelines.push((idx, comp_path, tl));
                }
            }
            CompositionRefAst::Inline(inl) => {
                check_extra_fields(
                    &inl.extra,
                    mode,
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_composition(&inl.id),
                    &mut report,
                );
                let meta = CompositionMetaAst {
                    id: inl.id.clone(),
                    name: inl.name.clone(),
                    width: inl.width,
                    height: inl.height,
                    fps: inl.fps,
                    timebase: inl.timebase.clone(),
                    duration: inl.duration,
                    background: inl.background.clone(),
                    color: inl.color.clone(),
                    defaults: inl.defaults.clone(),
                    effects: inl.effects.clone(),
                    audio_react: inl.audio_react.clone(),
                    camera: inl.camera.clone(),
                    extra: BTreeMap::new(),
                };
                let compiled = compile_composition(
                    &meta,
                    &inl.assets,
                    &inl.components,
                    &inl.layers,
                    &settings,
                    &ast.project.settings.defaults,
                    &project_assets,
                    &project_components,
                    &project_fonts,
                    &inl.fonts,
                    base_dir,
                    base_dir,
                    project_path,
                    mode,
                    &mut report,
                );
                let idx = compiled_comps.len();
                compiled_comps.push(compiled);
                if let Some(tl) = &inl.timeline {
                    embedded_timelines.push((idx, project_path.to_path_buf(), tl.clone()));
                }
            }
        }
    }

    let default_comp = if let Some(def) = &ast.default_composition {
        if !compiled_comps.iter().any(|c| &c.id == def) && !seen_comp_ids.contains(def) {
            report.push(Diagnostic::error(
                "E012",
                format!("default_composition '{def}' does not match any declared composition"),
                DiagnosticLocation::default()
                    .with_file(project_path)
                    .with_property("default_composition"),
            ));
        }
        def.clone()
    } else {
        compiled_comps
            .first()
            .map(|c| c.id.clone())
            .unwrap_or_default()
    };

    // Collect known timeline IDs for cross-timeline reference validation.
    let mut seen_timeline_ids = HashSet::new();
    let mut declared_timeline_ids = HashSet::new();
    for tl_ast in &ast.timelines {
        declared_timeline_ids.insert(tl_ast.id.clone());
    }

    let mut compiled_timelines = Vec::new();
    for tl_ast in &ast.timelines {
        if !seen_timeline_ids.insert(tl_ast.id.clone()) {
            report.push(Diagnostic::error(
                "E060",
                format!("duplicate timeline id '{}'", tl_ast.id),
                DiagnosticLocation::default()
                    .with_file(project_path)
                    .with_property(format!("timelines.{}", tl_ast.id)),
            ));
            continue;
        }
        let compiled_tl = compile_timeline(
            tl_ast,
            settings.timebase,
            settings.duration_seconds,
            &settings.color.palette,
            &compiled_comps,
            &declared_timeline_ids,
            &project_assets,
            project_path,
            None,
            mode,
            &mut report,
        );
        compiled_timelines.push(compiled_tl);
    }

    // Compile embedded composition timelines (for nested composition timelines).
    for (comp_idx, comp_path, tl_ast) in embedded_timelines {
        let (comp_id, comp_tb, comp_dur, comp_palette) = {
            let c = &compiled_comps[comp_idx];
            (
                c.id.clone(),
                c.timebase,
                c.duration_seconds,
                c.color.palette.clone(),
            )
        };
        let compiled_tl = compile_timeline(
            &tl_ast,
            comp_tb,
            comp_dur,
            &comp_palette,
            &compiled_comps,
            &declared_timeline_ids,
            &project_assets,
            &comp_path,
            Some(&comp_id),
            mode,
            &mut report,
        );
        compiled_comps[comp_idx].timeline = Some(compiled_tl);
    }

    // Detect cyclic timeline or nested composition references.
    detect_timeline_cycles(
        &compiled_timelines,
        &compiled_comps,
        project_path,
        &mut report,
    );

    let default_timeline = if let Some(def_tl) = &ast.default_timeline {
        if !compiled_timelines.iter().any(|t| &t.id == def_tl) {
            report.push(Diagnostic::error(
                "E061",
                format!("default_timeline '{def_tl}' does not match any declared timeline"),
                DiagnosticLocation::default()
                    .with_file(project_path)
                    .with_property("default_timeline"),
            ));
        }
        Some(def_tl.clone())
    } else {
        compiled_timelines.first().map(|t| t.id.clone())
    };

    for composition in &mut compiled_comps {
        composition.characters = character_library.clone();
        composition.physics = physics_scene.clone();
    }

    let project = if report.has_errors() {
        None
    } else {
        Some(CompiledProject {
            name: ast.project.name,
            version: ast.project.version,
            description: ast.project.description,
            author: ast.project.author,
            tags: ast.project.tags,
            metadata: ast.project.metadata,
            settings,
            assets: project_assets,
            fonts: project_fonts,
            compositions: compiled_comps,
            default_composition: default_comp,
            timelines: compiled_timelines,
            default_timeline,
            variables: resolved_variables,
        })
    };

    Ok(CompileOutput { project, report })
}

fn resolve_validation_mode(
    yaml_val: Option<&str>,
    override_mode: Option<ValidationMode>,
    file: &Path,
    report: &mut DiagnosticReport,
) -> ValidationMode {
    if let Some(m) = override_mode {
        return m;
    }
    match yaml_val.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("strict") => ValidationMode::Strict,
        Some("permissive") => ValidationMode::Permissive,
        Some(other) => {
            report.push(
                Diagnostic::warning(
                    "W001",
                    format!("unknown validation mode '{other}', falling back to strict"),
                    DiagnosticLocation::default()
                        .with_file(file)
                        .with_property("validation"),
                )
                .with_hint("Use `validation: strict` or `validation: permissive`."),
            );
            ValidationMode::Strict
        }
    }
}

fn compile_settings(
    ast: &SettingsAst,
    file: &Path,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> CompiledSettings {
    if ast.width == 0 || ast.height == 0 {
        report.push(Diagnostic::error(
            "E004",
            format!(
                "canvas dimensions {}x{} must be positive",
                ast.width, ast.height
            ),
            DiagnosticLocation::default()
                .with_file(file)
                .with_property("project.settings"),
        ));
    }
    if !ast.fps.is_finite() || ast.fps <= 0.0 {
        report.push(Diagnostic::error(
            "E005",
            format!("fps ({}) must be a positive finite number", ast.fps),
            DiagnosticLocation::default()
                .with_file(file)
                .with_property("project.settings.fps"),
        ));
    }

    let fps = if ast.fps.is_finite() && ast.fps > 0.0 {
        ast.fps
    } else {
        30.0
    };
    let timebase = if let Some(tb_str) = &ast.timebase {
        match Timebase::parse_str(tb_str) {
            Ok(tb) => tb,
            Err(msg) => {
                report.push(Diagnostic::error(
                    "E005",
                    msg,
                    DiagnosticLocation::default()
                        .with_file(file)
                        .with_property("project.settings.timebase"),
                ));
                Timebase::from_fps(fps).unwrap_or_default()
            }
        }
    } else {
        Timebase::from_fps(fps).unwrap_or_default()
    };
    let effective_fps = timebase.fps();
    let duration_seconds = ast.duration.resolve_seconds(effective_fps);
    if !duration_seconds.is_finite() || duration_seconds < 0.0 {
        report.push(Diagnostic::error(
            "E006",
            format!("duration '{}' must be non-negative", ast.duration),
            DiagnosticLocation::default()
                .with_file(file)
                .with_property("project.settings.duration"),
        ));
    }

    let color = compile_color_config(
        &ast.color,
        DiagnosticLocation::default()
            .with_file(file)
            .with_property("project.settings.color"),
        mode,
        report,
    );

    let background = resolve_color(
        &ast.background,
        &color.palette,
        DiagnosticLocation::default()
            .with_file(file)
            .with_property("project.settings.background"),
        mode,
        report,
    )
    .unwrap_or(RgbaColor::new(16, 21, 31, 255));

    CompiledSettings {
        width: ast.width,
        height: ast.height,
        fps: effective_fps,
        timebase,
        duration_seconds: duration_seconds.max(0.0),
        background,
        color,
    }
}

fn compile_color_config(
    ast: &ColorConfigAst,
    loc: DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> CompiledColorConfig {
    check_extra_fields(&ast.extra, mode, loc.clone(), report);

    let color_space = match &ast.color_space {
        Some(cs) => match ColorSpace::parse(cs) {
            Ok(v) => v,
            Err(msg) => {
                report.push(Diagnostic::mode_based(mode, "E007", msg, loc.clone()));
                ColorSpace::Srgb
            }
        },
        None => ColorSpace::Srgb,
    };

    let bit_depth = match ast.bit_depth {
        Some(b @ (8 | 10 | 16)) => b,
        Some(other) => {
            report.push(
                Diagnostic::mode_based(
                    mode,
                    "E008",
                    format!("unsupported bit_depth {other}; expected 8, 10, or 16"),
                    loc.clone(),
                )
                .with_hint("Use 8, 10, or 16."),
            );
            8
        }
        None => 8,
    };

    let alpha_mode = match &ast.alpha_mode {
        Some(am) => match AlphaMode::parse(am) {
            Ok(v) => v,
            Err(msg) => {
                report.push(Diagnostic::mode_based(mode, "E009", msg, loc.clone()));
                AlphaMode::Straight
            }
        },
        None => AlphaMode::Straight,
    };

    let mut palette = BTreeMap::new();
    for (name, val) in &ast.palette {
        match RgbaColor::parse(val) {
            Ok(c) => {
                palette.insert(name.clone(), c);
            }
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E009",
                    format!("invalid palette color '{name}': {msg}"),
                    loc.clone().with_property(format!("palette.{name}")),
                ));
            }
        }
    }

    CompiledColorConfig {
        color_space,
        bit_depth,
        alpha_mode,
        palette,
    }
}

fn compile_assets(
    ast: &AssetsAst,
    resolve_dir: &Path,
    file: &Path,
    comp_id: Option<&str>,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> BTreeMap<String, CompiledAsset> {
    let mut out = BTreeMap::new();
    struct AssetEntryRaw {
        id: String,
        kind: String,
        src: String,
        preload: bool,
        metadata: BTreeMap<String, String>,
        sequence: Option<SequenceAst>,
    }
    let entries: Vec<AssetEntryRaw> = match ast {
        AssetsAst::Map(map) => map
            .iter()
            .map(|(id, entry)| match entry {
                AssetEntryAst::Path(src) => AssetEntryRaw {
                    id: id.clone(),
                    kind: "auto".to_string(),
                    src: src.clone(),
                    preload: false,
                    metadata: BTreeMap::new(),
                    sequence: None,
                },
                AssetEntryAst::Full(def) => {
                    let mut loc = DiagnosticLocation::default()
                        .with_file(file)
                        .with_property(format!("assets.{id}"));
                    if let Some(cid) = comp_id {
                        loc = loc.with_composition(cid);
                    }
                    check_extra_fields(&def.extra, mode, loc, report);
                    AssetEntryRaw {
                        id: id.clone(),
                        kind: def.kind.clone(),
                        src: def.src.clone(),
                        preload: def.preload,
                        metadata: def.metadata.clone(),
                        sequence: def.sequence.clone(),
                    }
                }
            })
            .collect(),
        AssetsAst::List(items) => items
            .iter()
            .map(|item| {
                let mut loc = DiagnosticLocation::default()
                    .with_file(file)
                    .with_property(format!("assets.{}", item.id));
                if let Some(cid) = comp_id {
                    loc = loc.with_composition(cid);
                }
                check_extra_fields(&item.extra, mode, loc, report);
                AssetEntryRaw {
                    id: item.id.clone(),
                    kind: item.kind.clone(),
                    src: item.src.clone(),
                    preload: item.preload,
                    metadata: item.metadata.clone(),
                    sequence: item.sequence.clone(),
                }
            })
            .collect(),
    };

    for AssetEntryRaw {
        id,
        kind: kind_str,
        src,
        preload,
        metadata,
        sequence,
    } in entries
    {
        let mut loc = DiagnosticLocation::default()
            .with_file(file)
            .with_property(format!("assets.{id}"));
        if let Some(cid) = comp_id {
            loc = loc.with_composition(cid);
        }

        if out.contains_key(&id) {
            report.push(Diagnostic::error(
                "E021",
                format!("duplicate asset id '{id}'"),
                loc.clone(),
            ));
            continue;
        }

        let kind = match AssetKind::parse(&kind_str, &src) {
            Ok(k) => k,
            Err(msg) => {
                report.push(Diagnostic::mode_based(mode, "E022", msg, loc.clone()));
                AssetKind::Data
            }
        };

        let resolved_path = resolve_dir.join(&src);
        let is_sequence = sequence.is_some();
        if !is_sequence && !resolved_path.exists() {
            report.push(
                Diagnostic::mode_based(
                    mode,
                    "E020",
                    format!(
                        "asset '{id}' references missing file '{}'",
                        resolved_path.display()
                    ),
                    loc.clone(),
                )
                .with_hint("Check that the asset path is correct relative to the project/composition file."),
            );
        }
        if is_sequence {
            let Some(seq) = &sequence else { continue };
            if seq.count == 0 {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E023",
                    format!("sequence asset '{id}' requires count > 0"),
                    loc.clone(),
                ));
                continue;
            }
            if !(seq.fps.is_finite() && seq.fps > 0.0) {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E023",
                    format!("sequence asset '{id}' fps must be positive"),
                    loc.clone(),
                ));
                continue;
            }
            if crate::assets::parse_sequence_pattern(&resolved_path).is_none() {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E023",
                    format!(
                        "sequence asset '{id}' src '{}' must contain a '%0Nd' pattern",
                        src
                    ),
                    loc.clone(),
                ));
                continue;
            }
        }

        let compiled_sequence = sequence.map(|seq| CompiledSequence {
            pattern: resolved_path.clone(),
            start: seq.start,
            count: seq.count,
            fps: seq.fps,
        });

        out.insert(
            id.clone(),
            CompiledAsset {
                id,
                kind,
                src,
                resolved_path,
                preload,
                metadata,
                sequence: compiled_sequence,
            },
        );
    }

    out
}

fn collect_components(
    ast: &ComponentsAst,
    file: &Path,
    comp_id: Option<&str>,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> BTreeMap<String, ComponentDefAst> {
    let mut out = BTreeMap::new();
    match ast {
        ComponentsAst::Map(map) => {
            for (id, def) in map {
                let mut loc = DiagnosticLocation::default()
                    .with_file(file)
                    .with_property(format!("components.{id}"));
                if let Some(cid) = comp_id {
                    loc = loc.with_composition(cid);
                }
                check_extra_fields(&def.extra, mode, loc, report);
                out.insert(id.clone(), def.clone());
            }
        }
        ComponentsAst::List(items) => {
            for item in items {
                let mut loc = DiagnosticLocation::default()
                    .with_file(file)
                    .with_property(format!("components.{}", item.id));
                if let Some(cid) = comp_id {
                    loc = loc.with_composition(cid);
                }
                check_extra_fields(&item.extra, mode, loc, report);
                if out.contains_key(&item.id) {
                    report.push(Diagnostic::error(
                        "E034",
                        format!("duplicate component id '{}'", item.id),
                        DiagnosticLocation::default()
                            .with_file(file)
                            .with_property(format!("components.{}", item.id)),
                    ));
                    continue;
                }
                out.insert(
                    item.id.clone(),
                    ComponentDefAst {
                        name: item.name.clone(),
                        params: item.params.clone(),
                        defaults: item.defaults.clone(),
                        objects: item.objects.clone(),
                        extra: BTreeMap::new(),
                    },
                );
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn validate_effect(effect: &Effect) -> Result<(), String> {
    let finite = |v: f32, name: &str| {
        if v.is_finite() {
            Ok(())
        } else {
            Err(format!("{name} must be finite"))
        }
    };
    match effect {
        Effect::GaussianBlur { radius } => {
            finite(*radius, "radius")?;
            if *radius < 0.0 {
                return Err("radius must be >= 0".into());
            }
        }
        Effect::MotionBlur {
            angle_degrees,
            distance,
            samples,
        } => {
            finite(*angle_degrees, "angle_degrees")?;
            finite(*distance, "distance")?;
            if !(2..=32).contains(samples) {
                return Err("samples must be between 2 and 32".into());
            }
        }
        Effect::DropShadow {
            dx,
            dy,
            blur,
            opacity,
            ..
        }
        | Effect::InnerShadow {
            dx,
            dy,
            blur,
            opacity,
            ..
        } => {
            finite(*dx, "dx")?;
            finite(*dy, "dy")?;
            finite(*blur, "blur")?;
            finite(*opacity, "opacity")?;
            if *blur < 0.0 {
                return Err("blur must be >= 0".into());
            }
        }
        Effect::Glow {
            radius, intensity, ..
        } => {
            finite(*radius, "radius")?;
            finite(*intensity, "intensity")?;
            if *radius < 0.0 {
                return Err("radius must be >= 0".into());
            }
        }
        Effect::HueSaturation {
            hue_degrees,
            saturation,
            brightness,
        } => {
            finite(*hue_degrees, "hue_degrees")?;
            finite(*saturation, "saturation")?;
            finite(*brightness, "brightness")?;
        }
        Effect::Exposure { stops } => finite(*stops, "stops")?,
        Effect::Contrast { amount, pivot } => {
            finite(*amount, "amount")?;
            finite(*pivot, "pivot")?;
        }
        Effect::Vignette {
            amount,
            radius,
            softness,
        } => {
            finite(*amount, "amount")?;
            finite(*radius, "radius")?;
            finite(*softness, "softness")?;
            if *softness <= 0.0 {
                return Err("softness must be > 0".into());
            }
        }
        Effect::Grain { amount, .. } => finite(*amount, "amount")?,
        Effect::Pixelate { block_size } => {
            if *block_size == 0 {
                return Err("block_size must be >= 1".into());
            }
        }
        Effect::WaveDistortion {
            amplitude,
            wavelength,
            phase,
            ..
        } => {
            finite(*amplitude, "amplitude")?;
            finite(*wavelength, "wavelength")?;
            finite(*phase, "phase")?;
            if wavelength.abs() < 0.001 {
                return Err("wavelength magnitude must be >= 0.001".into());
            }
        }
        Effect::ChromaticAberration {
            amount,
            angle_degrees,
        } => {
            finite(*amount, "amount")?;
            finite(*angle_degrees, "angle_degrees")?;
        }
        Effect::DisplacementMap { amount, .. } => {
            finite(*amount, "amount")?;
            if *amount < 0.0 {
                return Err("amount must be >= 0".into());
            }
        }
        Effect::RimLight {
            angle_degrees,
            width,
            intensity,
            ..
        } => {
            finite(*angle_degrees, "angle_degrees")?;
            finite(*width, "width")?;
            finite(*intensity, "intensity")?;
            if *width < 0.0 {
                return Err("width must be >= 0".into());
            }
            if !(0.0..=1.0).contains(intensity) {
                return Err("intensity must be within 0.0..=1.0".into());
            }
        }
        Effect::SoftShadow {
            dx,
            dy,
            blur,
            opacity,
            ..
        } => {
            finite(*dx, "dx")?;
            finite(*dy, "dy")?;
            finite(*blur, "blur")?;
            finite(*opacity, "opacity")?;
            if *blur < 0.0 {
                return Err("blur must be >= 0".into());
            }
            if !(0.0..=1.0).contains(opacity) {
                return Err("opacity must be within 0.0..=1.0".into());
            }
        }
        Effect::DirectionalFade {
            angle_degrees,
            span,
            ..
        } => {
            finite(*angle_degrees, "angle_degrees")?;
            finite(*span, "span")?;
            if *span <= 0.0 {
                return Err("span must be > 0".into());
            }
        }
    }
    Ok(())
}

fn compile_effect_stack(value: &serde_yaml::Value) -> Result<EffectChain, String> {
    let entries = value
        .as_sequence()
        .ok_or_else(|| "effects must be a YAML sequence".to_string())?;
    let mut static_effects = Vec::new();
    let mut animated_effects = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let mut map = entry
            .as_mapping()
            .cloned()
            .ok_or_else(|| format!("effects[{index}] must be a mapping"))?;
        let animate_key = serde_yaml::Value::String("animate".to_string());
        let animation = map.remove(&animate_key);
        let effect: Effect = serde_yaml::from_value(serde_yaml::Value::Mapping(map))
            .map_err(|e| format!("effects[{index}]: {e}"))?;
        validate_effect(&effect).map_err(|e| format!("effects[{index}]: {e}"))?;
        if let Some(animation) = animation {
            let props = animation
                .as_mapping()
                .ok_or_else(|| format!("effects[{index}].animate must be a mapping"))?;
            let mut automations = Vec::new();
            for (property, frames) in props {
                let property = property
                    .as_str()
                    .ok_or_else(|| {
                        format!("effects[{index}] animation property names must be strings")
                    })?
                    .to_string();
                if !crate::compositing::supports_automation_property(&effect, &property) {
                    return Err(format!(
                        "effects[{index}] does not support animated property '{property}'"
                    ));
                }
                let frames = frames.as_sequence().ok_or_else(|| {
                    format!("effects[{index}].animate.{property} must be a sequence")
                })?;
                let mut keyframes = Vec::new();
                for (frame_index, frame) in frames.iter().enumerate() {
                    let fm = frame.as_mapping().ok_or_else(|| {
                        format!(
                            "effects[{index}].animate.{property}[{frame_index}] must be a mapping"
                        )
                    })?;
                    let time_key = serde_yaml::Value::String("time".to_string());
                    let value_key = serde_yaml::Value::String("value".to_string());
                    let time=fm.get(&time_key).and_then(serde_yaml::Value::as_f64).ok_or_else(||format!("effects[{index}].animate.{property}[{frame_index}].time must be numeric seconds"))?;
                    let value=fm.get(&value_key).and_then(serde_yaml::Value::as_f64).ok_or_else(||format!("effects[{index}].animate.{property}[{frame_index}].value must be numeric"))? as f32;
                    if !time.is_finite() || time < 0.0 || !value.is_finite() {
                        return Err(format!("effects[{index}].animate.{property}[{frame_index}] has non-finite or negative time"));
                    }
                    if keyframes
                        .last()
                        .map(|k: &AutomationKeyframe| time <= k.time_seconds)
                        .unwrap_or(false)
                    {
                        return Err(format!("effects[{index}].animate.{property} keyframe times must be strictly increasing"));
                    }
                    keyframes.push(AutomationKeyframe {
                        time_seconds: time,
                        value,
                    });
                }
                if keyframes.is_empty() {
                    return Err(format!(
                        "effects[{index}].animate.{property} cannot be empty"
                    ));
                }
                automations.push(EffectAutomation {
                    property,
                    keyframes,
                });
            }
            animated_effects.push(AnimatedEffect {
                effect,
                automation: automations,
            });
        } else {
            static_effects.push(effect);
        }
    }
    Ok(EffectChain::new(static_effects).with_animated(animated_effects))
}

#[allow(clippy::too_many_arguments)]
fn compile_composition(
    meta: &CompositionMetaAst,
    comp_assets_ast: &AssetsAst,
    comp_components_ast: &ComponentsAst,
    layers_ast: &[LayerAst],
    project_settings: &CompiledSettings,
    project_defaults: &DefaultsAst,
    project_assets: &BTreeMap<String, CompiledAsset>,
    project_components: &BTreeMap<String, ComponentDefAst>,
    project_fonts: &[CompiledFontFace],
    comp_fonts_ast: &[FontFaceAst],
    project_dir: &Path,
    comp_dir: &Path,
    file: &Path,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> CompiledComposition {
    let comp_loc = DiagnosticLocation::default()
        .with_file(file)
        .with_composition(&meta.id);
    check_extra_fields(&meta.extra, mode, comp_loc.clone(), report);

    let width = meta.width.unwrap_or(project_settings.width);
    let height = meta.height.unwrap_or(project_settings.height);
    if width == 0 || height == 0 {
        report.push(Diagnostic::error(
            "E004",
            format!(
                "composition '{}' dimensions {width}x{height} must be positive",
                meta.id
            ),
            comp_loc.clone(),
        ));
    }

    let fps = meta.fps.unwrap_or(project_settings.fps);
    if !fps.is_finite() || fps <= 0.0 {
        report.push(Diagnostic::error(
            "E005",
            format!("composition '{}' fps ({fps}) must be positive", meta.id),
            comp_loc.clone().with_property("fps"),
        ));
    }
    let valid_fps = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        30.0
    };
    let timebase = if let Some(tb_str) = &meta.timebase {
        match Timebase::parse_str(tb_str) {
            Ok(tb) => tb,
            Err(msg) => {
                report.push(Diagnostic::error(
                    "E005",
                    msg,
                    comp_loc.clone().with_property("timebase"),
                ));
                Timebase::from_fps(valid_fps).unwrap_or(project_settings.timebase)
            }
        }
    } else if meta.fps.is_some() {
        Timebase::from_fps(valid_fps).unwrap_or(project_settings.timebase)
    } else {
        project_settings.timebase
    };
    let valid_fps = timebase.fps();

    let duration_seconds = meta
        .duration
        .map(|d| d.resolve_seconds(valid_fps))
        .unwrap_or(project_settings.duration_seconds);
    if !duration_seconds.is_finite() || duration_seconds < 0.0 {
        report.push(Diagnostic::error(
            "E006",
            format!("composition '{}' duration must be non-negative", meta.id),
            comp_loc.clone().with_property("duration"),
        ));
    }

    let mut color = project_settings.color.clone();
    if let Some(c_ast) = &meta.color {
        let local_color =
            compile_color_config(c_ast, comp_loc.clone().with_property("color"), mode, report);
        color.color_space = local_color.color_space;
        color.bit_depth = local_color.bit_depth;
        color.alpha_mode = local_color.alpha_mode;
        for (k, v) in local_color.palette {
            color.palette.insert(k, v);
        }
    }

    let background = match &meta.background {
        Some(bg_str) => resolve_color(
            bg_str,
            &color.palette,
            comp_loc.clone().with_property("background"),
            mode,
            report,
        )
        .unwrap_or(project_settings.background),
        None => project_settings.background,
    };

    let mut assets = project_assets.clone();
    let local_assets = compile_assets(
        comp_assets_ast,
        comp_dir,
        file,
        Some(&meta.id),
        mode,
        report,
    );
    for (k, v) in local_assets {
        assets.insert(k, v);
    }

    let mut components = project_components.clone();
    let local_components =
        collect_components(comp_components_ast, file, Some(&meta.id), mode, report);
    for (k, v) in local_components {
        components.insert(k, v);
    }

    // Font registry: project faces overlaid by composition faces (a local
    // face with the same family+weight+style replaces the project one).
    let mut fonts: Vec<CompiledFontFace> = project_fonts.to_vec();
    let local_fonts = compile_font_registry(
        comp_fonts_ast,
        &assets,
        project_dir,
        comp_dir,
        file,
        Some(&meta.id),
        mode,
        report,
    );
    for face in local_fonts {
        if let Some(existing) = fonts.iter_mut().find(|f| {
            f.family.eq_ignore_ascii_case(&face.family)
                && f.weight == face.weight
                && f.style.eq_ignore_ascii_case(&face.style)
        }) {
            *existing = face;
        } else {
            fonts.push(face);
        }
    }

    let comp_defaults = merge_defaults(project_defaults, meta.defaults.as_ref());

    let effective_layers: Vec<LayerAst> = layers_ast.to_vec();

    // Validate layer IDs & sort stably by (order, declaration_index)
    let mut seen_layer_ids = HashSet::new();
    let mut indexed_layers: Vec<(i32, usize, LayerAst)> = Vec::new();
    for (idx, layer) in effective_layers.into_iter().enumerate() {
        let layer_loc = comp_loc.clone().with_layer(&layer.id);
        check_extra_fields(&layer.extra, mode, layer_loc.clone(), report);
        if !seen_layer_ids.insert(layer.id.clone()) {
            report.push(Diagnostic::error(
                "E040",
                format!("duplicate layer id '{}'", layer.id),
                layer_loc,
            ));
            continue;
        }
        let order = layer.order.unwrap_or(idx as i32);
        indexed_layers.push((order, idx, layer));
    }
    indexed_layers.sort_by_key(|(order, idx, _)| (*order, *idx));

    // Expand components & flatten nested children per layer, keeping track of global object IDs in composition.
    let mut seen_object_ids = HashSet::new();
    let mut compiled_layers = Vec::new();

    for (order, _, layer) in indexed_layers {
        let layer_loc = comp_loc.clone().with_layer(&layer.id);
        let layer_visible = layer.visible.unwrap_or(true);
        let layer_opacity = resolve_opacity(
            layer.opacity,
            1.0,
            layer_loc.clone().with_property("opacity"),
            mode,
            report,
        );
        let blend_mode = match &layer.blend_mode {
            Some(b) => match BlendMode::parse(b) {
                Ok(m) => m,
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E044",
                        msg,
                        layer_loc.clone().with_property("blend_mode"),
                    ));
                    BlendMode::Normal
                }
            },
            None => BlendMode::Normal,
        };
        let layer_defaults = merge_defaults(&comp_defaults, layer.defaults.as_ref());

        // Expand objects (components + children) into a flat list of StagedObject
        let mut staged = Vec::new();
        for obj in &layer.objects {
            let mut comp_stack = Vec::new();
            expand_object(
                obj,
                None,
                &layer_defaults,
                &components,
                &mut comp_stack,
                &layer_loc,
                mode,
                report,
                &mut staged,
            );
        }

        // Check unique object IDs across the composition
        let mut layer_obj_map: HashMap<String, usize> = HashMap::new();
        let mut deduped = Vec::new();
        for item in staged {
            let obj_loc = layer_loc.clone().with_object(&item.ast.id);
            if !seen_object_ids.insert(item.ast.id.clone()) {
                report.push(Diagnostic::error(
                    "E041",
                    format!(
                        "duplicate object id '{}' in composition '{}'",
                        item.ast.id, meta.id
                    ),
                    obj_loc,
                ));
                continue;
            }
            layer_obj_map.insert(item.ast.id.clone(), deduped.len());
            deduped.push(item);
        }

        // Validate parent references and detect cycles
        for item in &deduped {
            if let Some(pid) = &item.parent_id {
                if !layer_obj_map.contains_key(pid) {
                    report.push(
                        Diagnostic::error(
                            "E042",
                            format!(
                                "object '{}' references unknown parent '{}'",
                                item.ast.id, pid
                            ),
                            layer_loc
                                .clone()
                                .with_object(&item.ast.id)
                                .with_property("parent"),
                        )
                        .with_hint("Ensure the parent object exists in the same layer."),
                    );
                }
            }
        }

        // Detect parent cycles and compute topological order (parents before children)
        let topo_order = topological_sort_objects(&deduped, &layer_obj_map, &layer_loc, report);

        // Compile each object in topological order so parent world transforms & inherited styles are ready!
        let mut compiled_by_idx: Vec<Option<CompiledObject>> = vec![None; deduped.len()];
        for idx in topo_order {
            let item = &deduped[idx];
            let parent_compiled = item
                .parent_id
                .as_ref()
                .and_then(|pid| layer_obj_map.get(pid))
                .and_then(|&pidx| compiled_by_idx[pidx].as_ref());

            let compiled_obj = compile_single_object(
                item,
                parent_compiled,
                width as f64,
                height as f64,
                valid_fps,
                layer_visible,
                layer_opacity,
                &color.palette,
                &assets,
                &fonts,
                project_dir,
                comp_dir,
                &layer_loc,
                mode,
                report,
            );
            compiled_by_idx[idx] = Some(compiled_obj);
        }

        let objects = compiled_by_idx.into_iter().flatten().collect();

        compiled_layers.push(CompiledLayer {
            id: layer.id,
            name: layer.name.unwrap_or_else(|| "Layer".to_string()),
            visible: layer_visible,
            opacity: layer_opacity,
            order,
            blend_mode,
            locked: layer.locked.unwrap_or(false),
            objects,
        });
    }

    let effects = match &meta.effects {
        Some(value) => match compile_effect_stack(value) {
            Ok(stack) => stack,
            Err(error) => {
                report.push(Diagnostic::error(
                    "E090",
                    format!("invalid composition effects: {error}"),
                    comp_loc.clone().with_property("effects"),
                ));
                EffectChain::new(Vec::new())
            }
        },
        None => EffectChain::new(Vec::new()),
    };

    let audio_react = match &meta.audio_react {
        Some(spec) => {
            let resolved = comp_dir.join(&spec.src);
            let exists = resolved.exists();
            if !exists {
                report.push(Diagnostic::error(
                    "E093",
                    format!("audio_react source '{}' does not exist", resolved.display()),
                    comp_loc.clone().with_property("audio_react.src"),
                ));
            }
            Some(crate::lang::ir::CompiledAudioReact {
                path: resolved,
                fps: if spec.fps > 0.0 { spec.fps } else { valid_fps },
                duration_seconds: spec
                    .duration
                    .map(|d| d.resolve_seconds(valid_fps))
                    .unwrap_or(duration_seconds),
                offset_seconds: spec
                    .offset
                    .map(|d| d.resolve_seconds(valid_fps))
                    .unwrap_or(0.0),
                gain: spec.gain,
                track: std::sync::Arc::new(std::sync::Mutex::new(None)),
            })
        }
        None => None,
    };

    CompiledComposition {
        id: meta.id.clone(),
        name: meta.name.clone().unwrap_or_else(|| meta.id.clone()),
        width,
        height,
        fps: valid_fps,
        timebase,
        duration_seconds: duration_seconds.max(0.0),
        background,
        color,
        layers: compiled_layers,
        effects,
        characters: CharacterLibrary::default(),
        physics: PhysicsScene::default(),
        physics_cache: std::sync::Arc::new(std::sync::Mutex::new(
            crate::physics::SimulationCache::with_capacity(24),
        )),
        audio_react,
        camera: meta.camera.as_ref().and_then(|cam| {
            compile_camera(cam, width, height, valid_fps, file, &meta.id, mode, report)
        }),
        timeline: None,
    }
}

/// Compile a composition camera declaration into base state + animation tracks.
#[allow(clippy::too_many_arguments)]
fn compile_camera(
    ast: &CameraAst,
    width: u32,
    height: u32,
    fps: f64,
    file: &Path,
    comp_id: &str,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<CompiledCamera> {
    let loc = DiagnosticLocation::default()
        .with_file(file)
        .with_composition(comp_id)
        .with_property("camera");
    check_extra_fields(&ast.extra, mode, loc.clone(), report);

    let vec3_from = |val: &AnimValueAst, default: [f64; 3]| -> [f64; 3] {
        match val {
            AnimValueAst::Scalar(s) => [*s, *s, 0.0],
            AnimValueAst::Vec2(v) => [v[0], v[1], 0.0],
            AnimValueAst::Vec3(v) => *v,
            AnimValueAst::ColorOrStr(s) => match s.trim().parse::<f64>() {
                Ok(n) => [n, n, 0.0],
                Err(_) => default,
            },
        }
    };

    let projection = match ast.projection.as_deref() {
        Some(p) => match CameraProjection::parse(p) {
            Ok(v) => v,
            Err(msg) => {
                report.push(Diagnostic::error(
                    "E112",
                    msg,
                    loc.clone().with_property("camera.projection"),
                ));
                CameraProjection::TwoD
            }
        },
        None => CameraProjection::TwoD,
    };

    // 3D perspective defaults match `CameraState::default()` (eye on +Z
    // looking at the origin); 2D keeps the legacy canvas-centred target.
    let (default_pos, default_target) = match projection {
        CameraProjection::Perspective => ([0.0, 0.0, 1000.0], [0.0, 0.0, 0.0]),
        CameraProjection::TwoD => (
            [0.0, 0.0, 0.0],
            [width as f64 / 2.0, height as f64 / 2.0, 0.0],
        ),
    };
    let mut base = crate::animation::CameraState {
        position: default_pos,
        target: default_target,
        rotation_deg: [0.0, 0.0, 0.0],
        zoom: 1.0,
        fov_deg: 45.0,
    };
    if let Some(p) = &ast.position {
        base.position = vec3_from(p, base.position);
    }
    if let Some(t) = ast.target.as_ref().or(ast.center.as_ref()) {
        base.target = vec3_from(t, base.target);
    }
    if let Some(z) = ast.zoom {
        if !z.is_finite() || z <= 0.0 {
            report.push(Diagnostic::error(
                "E111",
                format!("camera.zoom must be a positive number, got {z}"),
                loc.clone().with_property("camera.zoom"),
            ));
        } else {
            base.zoom = z;
        }
    }
    if let Some(r) = ast.rotation {
        base.rotation_deg = r.to_degrees_array();
    }
    if let Some(f) = ast.fov {
        if !f.is_finite() || !(1.0..179.0).contains(&f) {
            report.push(Diagnostic::error(
                "E112",
                format!("camera.fov must be between 1 and 179 degrees, got {f}"),
                loc.clone().with_property("camera.fov"),
            ));
        } else {
            base.fov_deg = f;
        }
    }

    // Native 3D pass settings (clip planes, procedural sky, bloom, SSAA).
    let mut settings3d = crate::three_d::Camera3dSettings::default();
    if let Some(v) = ast.near {
        if !v.is_finite() || v <= 0.0 {
            report.push(Diagnostic::error(
                "E112",
                format!("camera.near must be positive, got {v}"),
                loc.clone().with_property("camera.near"),
            ));
        } else {
            settings3d.near = v as f32;
        }
    }
    if let Some(v) = ast.far {
        if !v.is_finite() || v <= 0.0 {
            report.push(Diagnostic::error(
                "E112",
                format!("camera.far must be positive, got {v}"),
                loc.clone().with_property("camera.far"),
            ));
        } else {
            settings3d.far = v as f32;
        }
    }
    if let Some(s) = ast.sky.as_deref() {
        match crate::three_d::SkyKind::parse(s) {
            Ok(k) => settings3d.sky = k,
            Err(msg) => report.push(Diagnostic::error(
                "E112",
                msg,
                loc.clone().with_property("camera.sky"),
            )),
        }
    }
    if let Some(v) = ast.sky_density {
        if v.is_finite() && v >= 0.0 {
            settings3d.sky_density = v as f32;
        } else {
            report.push(Diagnostic::error(
                "E112",
                "camera.sky_density must be non-negative and finite".to_string(),
                loc.clone().with_property("camera.sky_density"),
            ));
        }
    }
    if let Some(v) = ast.sky_seed {
        if v.is_finite() {
            settings3d.sky_seed = v.abs() as u32;
        }
    }
    if let Some(v) = ast.sky_nebula {
        if v.is_finite() {
            settings3d.sky_nebula = v.clamp(0.0, 2.0) as f32;
        }
    }
    if let Some(v) = ast.bloom {
        if v.is_finite() && v >= 0.0 {
            settings3d.bloom = v as f32;
        } else {
            report.push(Diagnostic::error(
                "E112",
                "camera.bloom must be non-negative and finite".to_string(),
                loc.clone().with_property("camera.bloom"),
            ));
        }
    }
    if let Some(v) = ast.bloom_threshold {
        if v.is_finite() && v >= 0.0 {
            settings3d.bloom_threshold = v as f32;
        }
    }
    if let Some(v) = ast.bloom_radius {
        if v.is_finite() && v > 0.0 {
            settings3d.bloom_radius = v as f32;
        }
    }
    if let Some(v) = ast.exposure {
        if v.is_finite() && v >= 0.0 {
            settings3d.exposure = v as f32;
        } else {
            report.push(Diagnostic::error(
                "E112",
                "camera.exposure must be non-negative and finite".to_string(),
                loc.clone().with_property("camera.exposure"),
            ));
        }
    }
    if let Some(v) = ast.ssaa {
        settings3d.ssaa = v.clamp(1, 3);
    }

    let mut tracks = Vec::new();
    let palette: BTreeMap<String, RgbaColor> = BTreeMap::new();
    for (idx, a) in ast.animate.iter().enumerate() {
        let anim_loc = loc.clone().with_property(format!("animate.{}", a.property));
        check_extra_fields(&a.extra, mode, anim_loc.clone(), report);
        let prop = PropertyId::parse(&a.property);
        let is_camera_prop = matches!(
            prop,
            PropertyId::CameraPosition
                | PropertyId::CameraPositionX
                | PropertyId::CameraPositionY
                | PropertyId::CameraPositionZ
                | PropertyId::CameraTarget
                | PropertyId::CameraTargetX
                | PropertyId::CameraTargetY
                | PropertyId::CameraTargetZ
                | PropertyId::CameraRotation
                | PropertyId::CameraRotationX
                | PropertyId::CameraRotationY
                | PropertyId::CameraRotationZ
                | PropertyId::CameraZoom
                | PropertyId::CameraFov
        );
        if !is_camera_prop {
            report.push(Diagnostic::mode_based(
                mode,
                "E111",
                format!(
                    "camera.animate property '{}' is not a camera property (expected camera.zoom, camera.position(.x/.y), camera.target(.x/.y), camera.rotation(.z), camera.fov)",
                    a.property
                ),
                anim_loc,
            ));
            continue;
        }
        check_animation(a, mode, &anim_loc, report);
        let start_seconds = a.start.resolve_seconds(fps);
        let delay_extra = a.delay.map(|d| d.resolve_seconds(fps)).unwrap_or(0.0);
        let total_delay = (start_seconds + delay_extra).max(0.0);
        let duration_seconds = a.duration.resolve_seconds(fps).max(0.0);
        let repeat = match &a.repeat {
            None => RepeatCount::Once,
            Some(serde_yaml::Value::String(s)) if s.eq_ignore_ascii_case("infinite") => {
                RepeatCount::Infinite
            }
            Some(serde_yaml::Value::Number(n)) => {
                RepeatCount::Finite(n.as_u64().unwrap_or(1) as u32)
            }
            Some(_) => RepeatCount::Once,
        };
        let playback = PlaybackConfig {
            delay_seconds: total_delay,
            duration_seconds,
            repeat,
            yoyo: a.yoyo,
            reverse: a.reverse,
            composition: a
                .composition
                .as_deref()
                .map(CompositionMode::parse)
                .unwrap_or_default(),
        };
        let keyframes = if !a.keyframes.is_empty() {
            let mut kfs: Vec<Keyframe<PropertyValue>> = a
                .keyframes
                .iter()
                .filter_map(|kf| {
                    anim_val_to_prop(&kf.value, &palette).map(|pv| {
                        Keyframe::new(
                            kf.time.resolve_seconds(fps).max(0.0),
                            pv,
                            InterpolationMode::parse(&kf.easing),
                        )
                    })
                })
                .collect();
            kfs.sort_by(|x, y| {
                x.time_seconds
                    .partial_cmp(&y.time_seconds)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            kfs
        } else {
            let from_pv = a
                .from
                .as_ref()
                .and_then(|v| anim_val_to_prop(v, &palette))
                .unwrap_or(PropertyValue::Scalar(0.0));
            let to_pv =
                a.to.as_ref()
                    .and_then(|v| anim_val_to_prop(v, &palette))
                    .unwrap_or(PropertyValue::Scalar(1.0));
            vec![
                Keyframe::new(0.0, from_pv, InterpolationMode::parse(&a.easing)),
                Keyframe::new(duration_seconds, to_pv, InterpolationMode::Linear),
            ]
        };
        tracks.push(AnimationTrack {
            id: format!("{}::camera_{idx}", comp_id),
            property: prop,
            keyframes,
            playback,
            expression: a.expression.clone(),
            callbacks: Vec::new(),
        });
    }

    Some(CompiledCamera {
        base,
        tracks,
        projection,
        settings3d,
    })
}

/// Extract top-level `variables:` (mapping or list form), merge overrides, strip
/// the section, and substitute `${name}` placeholders in every string scalar.
fn resolve_project_variables(
    source: &str,
    ext: &str,
    project_path: &Path,
    overrides: &BTreeMap<String, String>,
    report: &mut DiagnosticReport,
) -> Result<(String, BTreeMap<String, String>)> {
    if overrides.is_empty() && !source.contains("${") {
        let declares_vars = match ext {
            "json" | "JSON" => serde_json::from_str::<serde_json::Value>(source)
                .ok()
                .and_then(|v| v.get("variables").cloned())
                .is_some(),
            _ => serde_yaml::from_str::<serde_yaml::Value>(source)
                .ok()
                .and_then(|v| {
                    v.as_mapping()
                        .and_then(|m| m.get(serde_yaml::Value::String("variables".to_string())))
                        .cloned()
                })
                .is_some(),
        };
        if !declares_vars {
            return Ok((source.to_string(), BTreeMap::new()));
        }
    }
    let mut value: serde_yaml::Value = match ext {
        "json" | "JSON" => serde_json::from_str(source)
            .with_context(|| format!("parsing {}", project_path.display()))?,
        _ => serde_yaml::from_str(source)
            .with_context(|| format!("parsing {}", project_path.display()))?,
    };
    let mut resolved: BTreeMap<String, String> = BTreeMap::new();
    if let serde_yaml::Value::Mapping(map) = &mut value {
        if let Some(vars) = map.remove(serde_yaml::Value::String("variables".to_string())) {
            let scalar_to_string = |v: &serde_yaml::Value| -> Option<String> {
                match v {
                    serde_yaml::Value::String(s) => Some(s.clone()),
                    serde_yaml::Value::Bool(b) => Some(b.to_string()),
                    serde_yaml::Value::Number(n) => {
                        if let Some(i) = n.as_i64() {
                            Some(i.to_string())
                        } else if let Some(u) = n.as_u64() {
                            Some(u.to_string())
                        } else {
                            n.as_f64().map(|f| {
                                if (f.fract()).abs() < 1e-12 {
                                    format!("{f:.0}")
                                } else {
                                    format!("{f}")
                                }
                            })
                        }
                    }
                    _ => None,
                }
            };
            match vars {
                serde_yaml::Value::Mapping(m) => {
                    for (k, v) in m {
                        let Some(name) = k.as_str() else {
                            continue;
                        };
                        let val = if let serde_yaml::Value::Mapping(meta) = &v {
                            meta.get(serde_yaml::Value::String("default".to_string()))
                                .or_else(|| {
                                    meta.get(serde_yaml::Value::String("value".to_string()))
                                })
                                .unwrap_or(&v)
                        } else {
                            &v
                        };
                        match scalar_to_string(val) {
                            Some(s) => {
                                resolved.insert(name.to_string(), s);
                            }
                            None => report.push(Diagnostic::error(
                                "E110",
                                format!("variable '{name}' must be a string, number, or boolean"),
                                DiagnosticLocation::default()
                                    .with_file(project_path)
                                    .with_property("variables"),
                            )),
                        }
                    }
                }
                serde_yaml::Value::Sequence(items) => {
                    for item in items {
                        let Some(meta) = item.as_mapping() else {
                            continue;
                        };
                        let name = meta
                            .get(serde_yaml::Value::String("id".to_string()))
                            .or_else(|| meta.get(serde_yaml::Value::String("name".to_string())))
                            .and_then(|v| v.as_str());
                        let Some(name) = name else {
                            report.push(Diagnostic::error(
                                "E110",
                                "variable list entries need an 'id' (or 'name') and 'default'",
                                DiagnosticLocation::default()
                                    .with_file(project_path)
                                    .with_property("variables"),
                            ));
                            continue;
                        };
                        let val = meta
                            .get(serde_yaml::Value::String("default".to_string()))
                            .or_else(|| meta.get(serde_yaml::Value::String("value".to_string())));
                        if let Some(v) = val.and_then(scalar_to_string) {
                            resolved.insert(name.to_string(), v);
                        } else {
                            report.push(Diagnostic::error(
                                "E110",
                                format!("variable '{name}' is missing a scalar 'default'"),
                                DiagnosticLocation::default()
                                    .with_file(project_path)
                                    .with_property("variables"),
                            ));
                        }
                    }
                }
                _ => report.push(Diagnostic::error(
                    "E110",
                    "variables must be a mapping of name: value or a list of {id, default}",
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_property("variables"),
                )),
            }
        }
    }
    for (k, v) in overrides {
        resolved.insert(k.clone(), v.clone());
    }
    let mut missing: Vec<String> = Vec::new();
    if !resolved.is_empty() || source.contains("${") {
        substitute_value_variables(&mut value, &resolved, &mut missing);
    }
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        report.push(Diagnostic::error(
            "E110",
            format!(
                "unknown variable(s) in template: {}. Declare them under top-level 'variables:' or pass --var name=value",
                missing.join(", ")
            ),
            DiagnosticLocation::default()
                .with_file(project_path)
                .with_property("variables"),
        ));
    }
    let out = match ext {
        "json" | "JSON" => serde_json::to_string_pretty(&value)?,
        _ => serde_yaml::to_string(&value)?,
    };
    Ok((out, resolved))
}

fn substitute_value_variables(
    value: &mut serde_yaml::Value,
    vars: &BTreeMap<String, String>,
    missing: &mut Vec<String>,
) {
    match value {
        serde_yaml::Value::String(s) => {
            *s = substitute_string_variables(s, vars, missing);
        }
        serde_yaml::Value::Sequence(items) => {
            for item in items {
                substitute_value_variables(item, vars, missing);
            }
        }
        serde_yaml::Value::Mapping(map) => {
            for (_, v) in map.iter_mut() {
                substitute_value_variables(v, vars, missing);
            }
        }
        _ => {}
    }
}

fn substitute_string_variables(
    input: &str,
    vars: &BTreeMap<String, String>,
    missing: &mut Vec<String>,
) -> String {
    if !input.contains("${") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find("${") {
        let before = &rest[..pos];
        // `$${name}` escapes the placeholder and emits a literal `${name}`.
        if before.ends_with('$') {
            out.push_str(before.strip_suffix('$').unwrap_or(before));
            out.push_str("${");
            rest = &rest[pos + 2..];
            if let Some(close) = rest.find('}') {
                out.push_str(&rest[..=close]);
                rest = &rest[close + 1..];
            }
            continue;
        }
        out.push_str(before);
        let after_open = &rest[pos + 2..];
        if let Some(close) = after_open.find('}') {
            let name = after_open[..close].trim().to_string();
            let valid = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.');
            if valid {
                if let Some(val) = vars.get(&name) {
                    out.push_str(val);
                } else {
                    missing.push(name.clone());
                    out.push_str("${");
                    out.push_str(&name);
                    out.push('}');
                }
            } else {
                out.push_str("${");
                out.push_str(&name);
                out.push('}');
            }
            rest = &after_open[close + 1..];
        } else {
            out.push_str("${");
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

struct StagedObject {
    ast: ObjectAst,
    parent_id: Option<String>,
    defaults: DefaultsAst,
}

#[allow(clippy::too_many_arguments)]
fn expand_object(
    obj: &ObjectAst,
    enclosing_parent: Option<&str>,
    inherited_defaults: &DefaultsAst,
    components: &BTreeMap<String, ComponentDefAst>,
    comp_stack: &mut Vec<String>,
    layer_loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
    out: &mut Vec<StagedObject>,
) {
    let obj_loc = layer_loc.clone().with_object(&obj.id);
    check_extra_fields(&obj.extra, mode, obj_loc.clone(), report);
    check_extra_fields(
        &obj.style.extra,
        mode,
        obj_loc.clone().with_property("style"),
        report,
    );

    let obj_defaults = merge_defaults(inherited_defaults, obj.defaults.as_ref());
    let effective_parent = obj
        .parent
        .clone()
        .or_else(|| enclosing_parent.map(ToString::to_string));

    let is_instance = obj.kind.eq_ignore_ascii_case("instance") || obj.component.is_some();
    if is_instance {
        let comp_name = match &obj.component {
            Some(c) => c.clone(),
            None => {
                report.push(Diagnostic::error(
                    "E030",
                    format!("instance object '{}' is missing `component` field", obj.id),
                    obj_loc.with_property("component"),
                ));
                return;
            }
        };

        if comp_stack.contains(&comp_name) {
            report.push(Diagnostic::error(
                "E031",
                format!(
                    "cyclic component instantiation detected: {} -> {}",
                    comp_stack.join(" -> "),
                    comp_name
                ),
                obj_loc.with_property("component"),
            ));
            return;
        }

        let comp_def = match components.get(&comp_name) {
            Some(d) => d,
            None => {
                report.push(
                    Diagnostic::error(
                        "E030",
                        format!(
                            "object '{}' references unknown component '{}'",
                            obj.id, comp_name
                        ),
                        obj_loc.with_property("component"),
                    )
                    .with_hint(
                        "Define the component under `components:` at project or composition level.",
                    ),
                );
                return;
            }
        };

        // Resolve component params + props
        let mut resolved_props: BTreeMap<String, String> = BTreeMap::new();
        for (pname, pspec) in &comp_def.params {
            match pspec {
                ParamSpecAst::Typed(tp) => {
                    if let Some(provided) = obj.props.get(pname) {
                        resolved_props.insert(pname.clone(), yaml_val_to_string(provided));
                    } else if let Some(def) = &tp.default {
                        resolved_props.insert(pname.clone(), yaml_val_to_string(def));
                    } else if tp.required {
                        report.push(Diagnostic::error(
                            "E032",
                            format!(
                                "instance '{}' of component '{}' is missing required prop '{}'",
                                obj.id, comp_name, pname
                            ),
                            obj_loc.clone().with_property(format!("props.{pname}")),
                        ));
                    }
                }
                ParamSpecAst::DefaultValue(val) => {
                    if let Some(provided) = obj.props.get(pname) {
                        resolved_props.insert(pname.clone(), yaml_val_to_string(provided));
                    } else {
                        resolved_props.insert(pname.clone(), yaml_val_to_string(val));
                    }
                }
            }
        }
        for (pname, pval) in &obj.props {
            if !comp_def.params.contains_key(pname) {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E033",
                    format!(
                        "unknown prop '{}' passed to component '{}' on instance '{}'",
                        pname, comp_name, obj.id
                    ),
                    obj_loc.clone().with_property(format!("props.{pname}")),
                ));
                resolved_props.insert(pname.clone(), yaml_val_to_string(pval));
            }
        }

        // Emit synthetic Group root for the instance
        let mut root_ast = obj.clone();
        root_ast.kind = "group".to_string();
        root_ast.children.clear();
        let instance_defaults = merge_defaults(&obj_defaults, comp_def.defaults.as_ref());
        out.push(StagedObject {
            ast: root_ast,
            parent_id: effective_parent,
            defaults: instance_defaults.clone(),
        });

        comp_stack.push(comp_name);
        for tmpl_child in &comp_def.objects {
            let mut instantiated = substitute_props(tmpl_child, &obj.id, &resolved_props);
            // If template child had an internal parent, scope it too
            if let Some(p) = &instantiated.parent {
                instantiated.parent = Some(format!("{}::{}", obj.id, p));
            }
            expand_object(
                &instantiated,
                Some(&obj.id),
                &instance_defaults,
                components,
                comp_stack,
                layer_loc,
                mode,
                report,
                out,
            );
        }
        comp_stack.pop();
        return;
    }

    let mut self_ast = obj.clone();
    let children = std::mem::take(&mut self_ast.children);
    out.push(StagedObject {
        ast: self_ast,
        parent_id: effective_parent,
        defaults: obj_defaults.clone(),
    });

    for child in &children {
        expand_object(
            child,
            Some(&obj.id),
            &obj_defaults,
            components,
            comp_stack,
            layer_loc,
            mode,
            report,
            out,
        );
    }
}

fn substitute_props(ast: &ObjectAst, prefix: &str, props: &BTreeMap<String, String>) -> ObjectAst {
    let mut cloned = ast.clone();
    cloned.id = format!("{prefix}::{}", ast.id);
    if let Some(t) = &cloned.text {
        cloned.text = Some(apply_template(t, props));
    }
    if let Some(s) = &cloned.src {
        cloned.src = Some(apply_template(s, props));
    }
    if let Some(a) = &cloned.asset {
        cloned.asset = Some(apply_template(a, props));
    }
    if let Some(f) = &cloned.style.fill {
        cloned.style.fill = Some(apply_template(f, props));
    }
    if let Some(c) = &cloned.style.color {
        cloned.style.color = Some(apply_template(c, props));
    }
    if let Some(f) = &cloned.style.font {
        cloned.style.font = Some(apply_template(f, props));
    }
    if let Some(p) = &cloned.path {
        cloned.path = Some(apply_template(p, props));
    }
    if let Some(p) = &cloned.morph_path {
        cloned.morph_path = Some(apply_template(p, props));
    }
    if let Some(p) = &cloned.clip_path {
        cloned.clip_path = Some(apply_template(p, props));
    }
    if let Some(p) = &cloned.text_path {
        cloned.text_path = Some(apply_template(p, props));
    }
    for span in &mut cloned.spans {
        span.text = apply_template(&span.text, props);
        if let Some(c) = &span.color {
            span.color = Some(apply_template(c, props));
        }
        if let Some(f) = &span.font {
            span.font = Some(apply_template(f, props));
        }
    }
    // Parameterize animation logic: expressions, tween endpoints and keyframe
    // values may reference component props (e.g. start/duration/accent).
    for anim in &mut cloned.animations {
        if let Some(expr) = &anim.expression {
            anim.expression = Some(apply_template(expr, props));
        }
        if let Some(AnimValueAst::ColorOrStr(s)) = anim.from.as_mut() {
            *s = apply_template(s, props);
        }
        if let Some(AnimValueAst::ColorOrStr(s)) = anim.to.as_mut() {
            *s = apply_template(s, props);
        }
        for kf in &mut anim.keyframes {
            if let AnimValueAst::ColorOrStr(s) = &mut kf.value {
                *s = apply_template(s, props);
            }
        }
    }
    if let Some(gradient) = &mut cloned.style.gradient {
        for stop in &mut gradient.stops {
            stop.color = apply_template(&stop.color, props);
        }
    }
    for stroke in &mut cloned.style.strokes {
        if let Some(c) = &stroke.color {
            stroke.color = Some(apply_template(c, props));
        }
        if let Some(gradient) = &mut stroke.gradient {
            for stop in &mut gradient.stops {
                stop.color = apply_template(&stop.color, props);
            }
        }
    }
    cloned.children = ast
        .children
        .iter()
        .map(|c| substitute_props(c, prefix, props))
        .collect();
    cloned
}

fn apply_template(input: &str, props: &BTreeMap<String, String>) -> String {
    let mut result = input.to_string();
    for (k, v) in props {
        let needle = format!("{{{{{k}}}}}");
        result = result.replace(&needle, v);
    }
    result
}

fn yaml_val_to_string(v: &serde_yaml::Value) -> String {
    match v {
        serde_yaml::Value::String(s) => s.clone(),
        serde_yaml::Value::Number(n) => n.to_string(),
        serde_yaml::Value::Bool(b) => b.to_string(),
        other => serde_yaml::to_string(other)
            .unwrap_or_default()
            .trim()
            .to_string(),
    }
}

fn topological_sort_objects(
    objects: &[StagedObject],
    index_map: &HashMap<String, usize>,
    layer_loc: &DiagnosticLocation,
    report: &mut DiagnosticReport,
) -> Vec<usize> {
    // State: 0 = unvisited, 1 = visiting, 2 = visited
    let mut state = vec![0u8; objects.len()];
    let mut order = Vec::with_capacity(objects.len());

    fn visit(
        idx: usize,
        objects: &[StagedObject],
        index_map: &HashMap<String, usize>,
        state: &mut [u8],
        order: &mut Vec<usize>,
        layer_loc: &DiagnosticLocation,
        report: &mut DiagnosticReport,
    ) {
        if state[idx] == 2 {
            return;
        }
        if state[idx] == 1 {
            report.push(Diagnostic::error(
                "E043",
                format!(
                    "parent-child cycle detected involving object '{}'",
                    objects[idx].ast.id
                ),
                layer_loc
                    .clone()
                    .with_object(&objects[idx].ast.id)
                    .with_property("parent"),
            ));
            return;
        }
        state[idx] = 1;
        if let Some(pid) = &objects[idx].parent_id {
            if let Some(&pidx) = index_map.get(pid) {
                visit(pidx, objects, index_map, state, order, layer_loc, report);
            }
        }
        state[idx] = 2;
        order.push(idx);
    }

    for i in 0..objects.len() {
        if state[i] == 0 {
            visit(
                i, objects, index_map, &mut state, &mut order, layer_loc, report,
            );
        }
    }
    order
}

#[allow(clippy::too_many_arguments)]
fn compile_single_object(
    item: &StagedObject,
    parent: Option<&CompiledObject>,
    comp_width: f64,
    comp_height: f64,
    fps: f64,
    layer_visible: bool,
    layer_opacity: f32,
    palette: &BTreeMap<String, RgbaColor>,
    assets: &BTreeMap<String, CompiledAsset>,
    font_registry: &[CompiledFontFace],
    project_dir: &Path,
    comp_dir: &Path,
    layer_loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> CompiledObject {
    let ast = &item.ast;
    let obj_loc = layer_loc.clone().with_object(&ast.id);

    let kind = match ObjectKind::parse(&ast.kind) {
        Some(k) => k,
        None => {
            report.push(
                Diagnostic::mode_based(
                    mode,
                    "E050",
                    format!("unknown object type '{}' on object '{}'", ast.kind, ast.id),
                    obj_loc.clone().with_property("type"),
                )
                .with_hint("Supported types: rect, rounded-rect, circle, ellipse, line, polygon, star, path, svg, text, image, group, null, mesh, light."),
            );
            ObjectKind::Custom(ast.kind.clone())
        }
    };

    let (ref_w, ref_h) = match parent {
        Some(p) if p.transform.size[0] > 0.0 && p.transform.size[1] > 0.0 => {
            (p.transform.size[0] as f64, p.transform.size[1] as f64)
        }
        _ => (comp_width, comp_height),
    };

    let pos = ast
        .position
        .map(|p| p.resolve3(ref_w, ref_h, 1.0))
        .unwrap_or([0.0, 0.0, 0.0]);

    let default_size = match kind {
        ObjectKind::Group | ObjectKind::Null => [0.0, 0.0],
        _ => [160.0, 100.0],
    };
    let size = ast
        .size
        .map(|s| s.resolve(ref_w, ref_h))
        .unwrap_or(default_size);

    if size[0] < 0.0 || size[1] < 0.0 {
        report.push(Diagnostic::mode_based(
            mode,
            "E051",
            format!(
                "negative size [{}, {}] on object '{}'",
                size[0], size[1], ast.id
            ),
            obj_loc.clone().with_property("size"),
        ));
    }

    let radius = ast
        .radius
        .map(|r| r.resolve(size[0].min(size[1]).max(1.0)) as f32);

    let scale = ast.scale.unwrap_or_default();
    let rotation_xyz = ast
        .rotation
        .map(|r| r.to_degrees_array())
        .unwrap_or([0.0, 0.0, 0.0]);
    let rotation_deg = rotation_xyz[2] as f32;

    let default_opacity = item
        .defaults
        .opacity
        .map(|o| o.to_unit() as f32)
        .unwrap_or(1.0);
    let opacity = resolve_opacity(
        ast.opacity,
        default_opacity,
        obj_loc.clone().with_property("opacity"),
        mode,
        report,
    );

    let anchor_spec = ast
        .anchor
        .or(item.defaults.anchor)
        .unwrap_or_else(AnchorPoint::top_left);
    let anchor = anchor_spec.resolve(size[0], size[1]);

    let pivot_spec = ast
        .pivot
        .or(item.defaults.pivot)
        .or(ast.anchor)
        .unwrap_or_else(AnchorPoint::center);
    let pivot = pivot_spec.resolve(size[0], size[1]);

    let visible = ast.visible.unwrap_or(true);
    let (
        parent_world_pos,
        parent_scale,
        parent_rot,
        parent_opacity,
        parent_visible,
        parent_world_z,
        parent_scale_z,
        parent_rot_xyz,
    ) = match parent {
        Some(p) => (
            p.transform.world_position,
            p.transform.world_scale,
            p.transform.world_rotation_deg,
            p.transform.effective_opacity,
            p.effective_visible,
            p.transform.world_position_z,
            p.transform.world_scale_z,
            p.transform.world_rotation_xyz_deg,
        ),
        None => (
            [0.0, 0.0],
            [1.0, 1.0],
            0.0,
            layer_opacity,
            layer_visible,
            0.0,
            1.0,
            [0.0, 0.0, 0.0],
        ),
    };

    let world_position = [
        parent_world_pos[0] + (pos[0] as f32) * parent_scale[0],
        parent_world_pos[1] + (pos[1] as f32) * parent_scale[1],
    ];
    let world_scale = [
        parent_scale[0] * (scale.x as f32),
        parent_scale[1] * (scale.y as f32),
    ];
    let world_position_z = parent_world_z + (pos[2] as f32) * parent_scale_z;
    let world_scale_z = parent_scale_z * (scale.z as f32);
    let local_rotation_xyz = [
        rotation_xyz[0] as f32,
        rotation_xyz[1] as f32,
        rotation_xyz[2] as f32,
    ];
    let world_rotation_xyz = [
        parent_rot_xyz[0] + local_rotation_xyz[0],
        parent_rot_xyz[1] + local_rotation_xyz[1],
        parent_rot_xyz[2] + local_rotation_xyz[2],
    ];

    let transform = CompiledTransform {
        position: [pos[0] as f32, pos[1] as f32],
        world_position,
        position_z: pos[2] as f32,
        world_position_z,
        size: [size[0] as f32, size[1] as f32],
        radius,
        scale: [scale.x as f32, scale.y as f32],
        world_scale,
        scale_z: scale.z as f32,
        world_scale_z,
        rotation_deg,
        world_rotation_deg: parent_rot + rotation_deg,
        rotation_xyz_deg: local_rotation_xyz,
        world_rotation_xyz_deg: world_rotation_xyz,
        opacity,
        effective_opacity: (parent_opacity * opacity).clamp(0.0, 1.0),
        anchor: [anchor[0] as f32, anchor[1] as f32],
        pivot: [pivot[0] as f32, pivot[1] as f32],
    };

    // Style inheritance: object -> parent style -> defaults
    let fill_str = ast.style.fill.as_deref().or(item.defaults.fill.as_deref());
    let fill = fill_str
        .and_then(|s| {
            resolve_color(
                s,
                palette,
                obj_loc.clone().with_property("style.fill"),
                mode,
                report,
            )
        })
        .or_else(|| parent.and_then(|p| p.style.fill));

    let color_str = ast
        .style
        .color
        .as_deref()
        .or(item.defaults.color.as_deref());
    let color = color_str
        .and_then(|s| {
            resolve_color(
                s,
                palette,
                obj_loc.clone().with_property("style.color"),
                mode,
                report,
            )
        })
        .or_else(|| parent.and_then(|p| p.style.color));

    let legacy_stroke = ast.style.stroke.as_deref().and_then(|s| {
        resolve_color(
            s,
            palette,
            obj_loc.clone().with_property("style.stroke"),
            mode,
            report,
        )
    });
    let legacy_stroke_width = ast
        .style
        .stroke_width
        .map(|w| w.resolve(size[0].min(size[1]).max(1.0)) as f32);

    // --- Paints & strokes (Phase 4) ---
    let fill_paint = compile_fill_paint(
        ast,
        size,
        palette,
        &obj_loc.clone().with_property("style"),
        mode,
        report,
    );
    let strokes = compile_strokes(
        ast,
        size,
        palette,
        legacy_stroke,
        legacy_stroke_width,
        &obj_loc.clone().with_property("style"),
        mode,
        report,
    );
    let stroke = strokes
        .first()
        .and_then(|s| s.paint.as_solid())
        .or(legacy_stroke);
    let stroke_width = strokes
        .first()
        .map(|s| s.width as f32)
        .or(legacy_stroke_width);

    let font_size = ast
        .style
        .font_size
        .or(item.defaults.font_size)
        .map(|v| v as f32)
        .or_else(|| parent.and_then(|p| p.style.font_size));

    // Font resolution: explicit family registry > @asset/path > parent.
    let requested_family = ast
        .style
        .font_family
        .as_deref()
        .or(item.defaults.font_family.as_deref());
    let requested_weight = ast.style.font_weight.or(item.defaults.font_weight);
    let mut resolved_font_weight = requested_weight;
    let mut font_path: Option<PathBuf> = None;
    if let Some(family) = requested_family {
        match resolve_font_face(font_registry, family, requested_weight) {
            Some(face) => {
                font_path = Some(face.path.clone());
                if resolved_font_weight.is_none() {
                    resolved_font_weight = Some(face.weight as f32);
                }
            }
            None => {
                report.push(
                    Diagnostic::mode_based(
                        mode,
                        "E082",
                        format!("unknown font family '{family}'"),
                        obj_loc.clone().with_property("style.font_family"),
                    )
                    .with_hint(
                        "Register the family under `fonts:` at project or composition level.",
                    ),
                );
            }
        }
    }
    if font_path.is_none() {
        let font_ref = ast.style.font.as_deref().or(item.defaults.font.as_deref());
        if let Some(fr) = font_ref {
            font_path = resolve_asset_or_path(
                fr,
                assets,
                project_dir,
                comp_dir,
                &obj_loc.clone().with_property("style.font"),
                mode,
                report,
            );
        } else {
            font_path = parent.and_then(|p| p.style.font_path.clone());
            if resolved_font_weight.is_none() {
                resolved_font_weight = parent.and_then(|p| p.style.font_weight);
            }
        }
    }
    let font_fallback_paths: Vec<PathBuf> = ast
        .style
        .font_fallbacks
        .iter()
        .filter_map(|fr| {
            resolve_asset_or_path(
                fr,
                assets,
                project_dir,
                comp_dir,
                &obj_loc.clone().with_property("style.font_fallbacks"),
                mode,
                report,
            )
        })
        .collect();

    // --- Text layout options (Phase 4) ---
    let align = match &ast.style.align {
        Some(a) => match crate::graphics::TextAlign::parse(a) {
            Ok(v) => v,
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E086",
                    msg,
                    obj_loc.clone().with_property("style.align"),
                ));
                crate::graphics::TextAlign::Left
            }
        },
        None => parent
            .map(|p| p.style.align)
            .unwrap_or(crate::graphics::TextAlign::Left),
    };
    let letter_spacing = match ast.style.letter_spacing {
        Some(v) if v.is_finite() => v as f32,
        Some(_) => {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                "style.letter_spacing must be finite".to_string(),
                obj_loc.clone().with_property("style.letter_spacing"),
            ));
            0.0
        }
        None => parent.map(|p| p.style.letter_spacing).unwrap_or(0.0),
    };
    let line_height = match ast.style.line_height {
        Some(v) if v.is_finite() && v > 0.0 => v as f32,
        Some(_) => {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                "style.line_height must be a positive finite ratio".to_string(),
                obj_loc.clone().with_property("style.line_height"),
            ));
            1.2
        }
        None => {
            let inherited = parent.map(|p| p.style.line_height).unwrap_or(0.0);
            if inherited > 0.0 {
                inherited
            } else {
                1.2
            }
        }
    };
    let wrap = ast.style.wrap.unwrap_or(false);
    let max_width: Option<f32> = match ast.style.max_width {
        Some(mw) => Some(mw.resolve(size[0].max(1.0)) as f32),
        None => {
            if wrap && ast.size.is_some() && size[0] > 0.0 {
                Some(size[0] as f32)
            } else {
                None
            }
        }
    };

    // Asset / src resolution for image objects
    let mut resolved_asset_id = None;
    let mut image_path = None;
    if let Some(aid) = &ast.asset {
        resolved_asset_id = Some(aid.clone());
        if let Some(asset) = assets.get(aid) {
            image_path = Some(asset.resolved_path.clone());
        } else {
            report.push(
                Diagnostic::error(
                    "E023",
                    format!("object '{}' references unknown asset '{}'", ast.id, aid),
                    obj_loc.clone().with_property("asset"),
                )
                .with_hint("Declare the asset under `assets:` at project or composition level."),
            );
        }
    } else if let Some(src) = &ast.src {
        image_path = resolve_asset_or_path(
            src,
            assets,
            project_dir,
            comp_dir,
            &obj_loc.clone().with_property("src"),
            mode,
            report,
        );
    }

    if kind == ObjectKind::Image && image_path.is_none() && ast.asset.is_none() && ast.src.is_none()
    {
        report.push(Diagnostic::mode_based(
            mode,
            "E052",
            format!("image object '{}' requires `asset` or `src`", ast.id),
            obj_loc.clone(),
        ));
    }

    if kind == ObjectKind::Text && ast.text.is_none() && ast.spans.is_empty() {
        report.push(Diagnostic::mode_based(
            mode,
            "E053",
            format!("text object '{}' is missing `text` content", ast.id),
            obj_loc.clone().with_property("text"),
        ));
    }

    // Sprite-sheet animation and image-sequence wiring.
    let mut compiled_sprite: Option<CompiledSprite> = None;
    let mut compiled_sequence: Option<CompiledSequence> = None;

    if let Some(aid) = &ast.asset {
        if let Some(asset) = assets.get(aid) {
            if let Some(seq) = &asset.sequence {
                compiled_sequence = Some(seq.clone());
            }
        }
    }

    if kind == ObjectKind::Sprite {
        if image_path.is_none() {
            report.push(Diagnostic::mode_based(
                mode,
                "E083",
                format!(
                    "sprite object '{}' requires `asset` or `src` (sprite sheet)",
                    ast.id
                ),
                obj_loc.clone(),
            ));
        }
        let frame_w = ast.frame_w.unwrap_or(0.0);
        let frame_h = ast.frame_h.unwrap_or(0.0);
        if frame_w <= 0.0 || frame_h <= 0.0 {
            report.push(Diagnostic::mode_based(
                mode,
                "E083",
                format!(
                    "sprite object '{}' requires positive `frame_w` and `frame_h`",
                    ast.id
                ),
                obj_loc.clone(),
            ));
        }
        let columns = ast.columns.unwrap_or(0);
        let anim = if let Some(states) = &ast.sprite_states {
            let mut states_compiled: Vec<CompiledSpriteState> = Vec::new();
            for s in states {
                states_compiled.push(CompiledSpriteState {
                    name: s.name.clone(),
                    frames: s.frames.clone(),
                    fps: if s.fps.is_finite() && s.fps > 0.0 {
                        s.fps
                    } else {
                        24.0
                    },
                    looping: s.loop_,
                });
            }
            let initial = ast
                .state
                .clone()
                .or_else(|| states_compiled.first().map(|s| s.name.clone()))
                .unwrap_or_default();
            let transitions: Vec<CompiledTransition> = ast
                .transitions
                .as_ref()
                .map(|ts| {
                    ts.iter()
                        .map(|t| CompiledTransition {
                            from: t.from.clone(),
                            to: t.to.clone(),
                            after_seconds: t.after.resolve_seconds(fps).max(0.0),
                        })
                        .collect()
                })
                .unwrap_or_default();
            SpriteAnim::States {
                states: states_compiled,
                initial,
                transitions,
            }
        } else if let Some(anim) = &ast.animation {
            if anim.frames.is_empty() {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E083",
                    format!("sprite '{}' animation has no frames", ast.id),
                    obj_loc.clone(),
                ));
            }
            SpriteAnim::Frames {
                frames: anim.frames.clone(),
                fps: if anim.fps.is_finite() && anim.fps > 0.0 {
                    anim.fps
                } else {
                    24.0
                },
                looping: anim.loop_,
            }
        } else {
            report.push(Diagnostic::mode_based(
                mode,
                "E083",
                format!(
                    "sprite object '{}' requires `animation` or `sprite_states`",
                    ast.id
                ),
                obj_loc.clone(),
            ));
            SpriteAnim::Frames {
                frames: Vec::new(),
                fps: 24.0,
                looping: true,
            }
        };
        if image_path.is_some() {
            compiled_sprite = Some(CompiledSprite {
                frame_w: frame_w as f32,
                frame_h: frame_h as f32,
                columns,
                anim,
            });
        }
    }

    // --- Vector shape geometry (Phase 4) ---
    let is_shape_kind = matches!(
        kind,
        ObjectKind::Rect
            | ObjectKind::RoundedRect
            | ObjectKind::Circle
            | ObjectKind::Ellipse
            | ObjectKind::Line
            | ObjectKind::Polygon
            | ObjectKind::Star
            | ObjectKind::Path
            | ObjectKind::Svg
    );
    let shape_path = if is_shape_kind {
        build_shape_path(
            ast,
            &kind,
            size,
            ref_w,
            ref_h,
            &image_path,
            &obj_loc,
            mode,
            report,
        )
    } else {
        if ast.path.is_some()
            || ast.morph_path.is_some()
            || ast.morph.is_some()
            || !ast.vertices.is_empty()
        {
            report.push(Diagnostic::mode_based(
                mode,
                "E083",
                format!(
                    "shape geometry (`path`/`vertices`/`morph`) has no effect on object '{}' of type '{}'",
                    ast.id, ast.kind
                ),
                obj_loc.clone(),
            ));
        }
        None
    };

    let fill_rule = match &ast.fill_rule {
        Some(fr) => match crate::graphics::FillRule::parse(fr) {
            Ok(v) => v,
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E085",
                    msg,
                    obj_loc.clone().with_property("fill_rule"),
                ));
                crate::graphics::FillRule::NonZero
            }
        },
        None => crate::graphics::FillRule::NonZero,
    };

    let clip_path = match &ast.clip_path {
        Some(cp) => match crate::graphics::path::parse_svg_path(cp) {
            Ok(p) => Some(p),
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E080",
                    format!("invalid clip_path: {msg}"),
                    obj_loc.clone().with_property("clip_path"),
                ));
                None
            }
        },
        None => None,
    };

    let mut trims: Vec<TrimSpec> = Vec::new();
    for modifier in &ast.modifiers {
        let mod_loc = obj_loc.clone().with_property("modifiers");
        check_extra_fields(&modifier.extra, mode, mod_loc.clone(), report);
        match modifier.kind.trim().to_ascii_lowercase().as_str() {
            "trim_path" | "trim" => {
                let start = modifier.start.unwrap_or(0.0);
                let end = modifier.end.unwrap_or(1.0);
                let offset = modifier.offset.unwrap_or(0.0);
                if !start.is_finite()
                    || !end.is_finite()
                    || !offset.is_finite()
                    || !(0.0..=1.0).contains(&start)
                    || !(0.0..=1.0).contains(&end)
                    || start > end
                {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E089",
                        format!(
                            "trim_path modifier on '{}' requires 0 <= start <= end <= 1 (got start={start}, end={end})",
                            ast.id
                        ),
                        mod_loc,
                    ));
                }
                trims.push(TrimSpec {
                    start: start.clamp(0.0, 1.0),
                    end: end.clamp(start.clamp(0.0, 1.0), 1.0),
                    offset,
                });
            }
            other => {
                report.push(
                    Diagnostic::mode_based(
                        mode,
                        "E084",
                        format!("unknown shape modifier '{other}' on object '{}'", ast.id),
                        mod_loc,
                    )
                    .with_hint("Supported modifiers: trim_path."),
                );
            }
        }
    }

    // --- Rich text spans, reveal, text-on-path (Phase 4) ---
    let mut compiled_spans: Vec<CompiledTextSpan> = Vec::new();
    for span in &ast.spans {
        let span_loc = obj_loc.clone().with_property("spans");
        check_extra_fields(&span.extra, mode, span_loc.clone(), report);
        let span_color = span.color.as_deref().and_then(|c| {
            resolve_color(
                c,
                palette,
                span_loc.clone().with_property("color"),
                mode,
                report,
            )
        });
        let span_font = span.font.as_deref().and_then(|f| {
            resolve_asset_or_path(
                f,
                assets,
                project_dir,
                comp_dir,
                &span_loc.clone().with_property("font"),
                mode,
                report,
            )
        });
        compiled_spans.push(CompiledTextSpan {
            text: span.text.clone(),
            color: span_color,
            font_path: span_font,
            font_size: span.font_size.map(|v| v as f32),
        });
    }
    if !compiled_spans.is_empty() && ast.text.is_some() {
        report.push(Diagnostic::warning(
            "W089",
            format!(
                "text object '{}' sets both `text` and `spans`; `spans` win and `text` is replaced by their concatenation",
                ast.id
            ),
            obj_loc.clone().with_property("spans"),
        ));
    }
    let compiled_text: Option<String> = if compiled_spans.is_empty() {
        ast.text.clone()
    } else {
        Some(compiled_spans.iter().map(|s| s.text.as_str()).collect())
    };

    let reveal: Option<TextRevealSpec> = match &ast.text_reveal {
        Some(rv) => {
            check_extra_fields(
                &rv.extra,
                mode,
                obj_loc.clone().with_property("text_reveal"),
                report,
            );
            let reveal_mode = match rv.mode.as_deref() {
                Some(m) => match crate::graphics::RevealMode::parse(m) {
                    Ok(v) => v,
                    Err(msg) => {
                        report.push(Diagnostic::mode_based(
                            mode,
                            "E086",
                            msg,
                            obj_loc.clone().with_property("text_reveal.mode"),
                        ));
                        crate::graphics::RevealMode::None
                    }
                },
                None => crate::graphics::RevealMode::None,
            };
            if kind != ObjectKind::Text && reveal_mode != crate::graphics::RevealMode::None {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E086",
                    format!("text_reveal has no effect on non-text object '{}'", ast.id),
                    obj_loc.clone().with_property("text_reveal"),
                ));
                None
            } else {
                Some(TextRevealSpec {
                    mode: reveal_mode,
                    start_seconds: rv.start.resolve_seconds(fps).max(0.0),
                    duration_seconds: rv.duration.resolve_seconds(fps).max(0.0),
                })
            }
        }
        None => None,
    };

    let (text_path, text_path_offset) = match &ast.text_path {
        Some(tp) => match crate::graphics::path::parse_svg_path(tp) {
            Ok(p) => {
                let total_len = p.length(0.25);
                let offset = ast
                    .text_path_offset
                    .map(|o| o.resolve(total_len.max(1.0)))
                    .unwrap_or(0.0);
                (Some(p), offset)
            }
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E080",
                    format!("invalid text_path: {msg}"),
                    obj_loc.clone().with_property("text_path"),
                ));
                (None, 0.0)
            }
        },
        None => (None, 0.0),
    };
    if text_path.is_some() && kind != ObjectKind::Text {
        report.push(Diagnostic::mode_based(
            mode,
            "E086",
            format!("text_path has no effect on non-text object '{}'", ast.id),
            obj_loc.clone().with_property("text_path"),
        ));
    }

    let mut animations = Vec::new();
    let mut animation_tracks = Vec::new();
    for (idx, a) in ast.animations.iter().enumerate() {
        let anim_loc = obj_loc
            .clone()
            .with_property(format!("animations.{}", a.property));
        check_extra_fields(&a.extra, mode, anim_loc.clone(), report);
        check_animation(a, mode, &anim_loc, report);
        let start_seconds = a.start.resolve_seconds(fps);
        let delay_extra = a.delay.map(|d| d.resolve_seconds(fps)).unwrap_or(0.0);
        let total_delay = (start_seconds + delay_extra).max(0.0);
        let duration_seconds = a.duration.resolve_seconds(fps);
        if start_seconds < 0.0 || delay_extra < 0.0 || duration_seconds < 0.0 {
            report.push(Diagnostic::error(
                "E054",
                format!("animation on '{}' has negative timing", ast.id),
                anim_loc,
            ));
        }

        let repeat = match &a.repeat {
            None => RepeatCount::Once,
            Some(serde_yaml::Value::String(s)) if s.eq_ignore_ascii_case("infinite") => {
                RepeatCount::Infinite
            }
            Some(serde_yaml::Value::Number(n)) => {
                RepeatCount::Finite(n.as_u64().unwrap_or(1) as u32)
            }
            Some(_) => RepeatCount::Once,
        };

        let playback = PlaybackConfig {
            delay_seconds: total_delay,
            duration_seconds: duration_seconds.max(0.0),
            repeat,
            yoyo: a.yoyo,
            reverse: a.reverse,
            composition: a
                .composition
                .as_deref()
                .map(CompositionMode::parse)
                .unwrap_or_default(),
        };

        if let Some(preset_name) = &a.preset {
            if let Some(preset) = AnimationPreset::parse(preset_name, a.amount) {
                animation_tracks.extend(preset.expand(
                    &format!("{}::preset_{idx}", ast.id),
                    [
                        transform.world_position[0] as f64,
                        transform.world_position[1] as f64,
                    ],
                    playback,
                ));
                continue;
            }
        }

        let from_scalar = a
            .from
            .as_ref()
            .and_then(|v| anim_val_to_prop(v, palette))
            .and_then(|v| v.as_scalar())
            .unwrap_or(0.0) as f32;
        let to_scalar =
            a.to.as_ref()
                .and_then(|v| anim_val_to_prop(v, palette))
                .and_then(|v| v.as_scalar())
                .unwrap_or(1.0) as f32;

        animations.push(CompiledAnimation {
            property: a.property.clone(),
            from: from_scalar,
            to: to_scalar,
            start_seconds: total_delay,
            duration_seconds: duration_seconds.max(0.0),
            easing: a.easing.clone(),
        });

        let mut keyframes = if !a.keyframes.is_empty() {
            let mut kfs: Vec<Keyframe<PropertyValue>> = a
                .keyframes
                .iter()
                .filter_map(|kf| {
                    anim_val_to_prop(&kf.value, palette).map(|pv| {
                        Keyframe::new(
                            kf.time.resolve_seconds(fps).max(0.0),
                            pv,
                            InterpolationMode::parse(&kf.easing),
                        )
                    })
                })
                .collect();
            kfs.sort_by(|x, y| {
                x.time_seconds
                    .partial_cmp(&y.time_seconds)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            kfs
        } else {
            let from_pv = a
                .from
                .as_ref()
                .and_then(|v| anim_val_to_prop(v, palette))
                .unwrap_or(PropertyValue::Scalar(0.0));
            let to_pv =
                a.to.as_ref()
                    .and_then(|v| anim_val_to_prop(v, palette))
                    .unwrap_or(PropertyValue::Scalar(1.0));
            vec![
                Keyframe::new(0.0, from_pv, InterpolationMode::parse(&a.easing)),
                Keyframe::new(duration_seconds.max(0.0), to_pv, InterpolationMode::Linear),
            ]
        };

        if keyframes.is_empty() {
            keyframes.push(Keyframe::new(
                0.0,
                PropertyValue::Scalar(0.0),
                InterpolationMode::Linear,
            ));
        }

        animation_tracks.push(AnimationTrack {
            id: format!("{}::track_{idx}", ast.id),
            property: PropertyId::parse(&a.property),
            keyframes,
            playback,
            expression: a.expression.clone(),
            callbacks: Vec::new(),
        });
    }

    // Per-object effect stack: lets a single object get its own blur, glow,
    // drop shadow, etc. without affecting the rest of the composition.
    let effects = match &ast.effects {
        Some(value) => match compile_effect_stack(value) {
            Ok(stack) => stack,
            Err(error) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E090",
                    format!("invalid object effects: {error}"),
                    obj_loc.clone().with_property("effects"),
                ));
                EffectChain::new(Vec::new())
            }
        },
        None => EffectChain::new(Vec::new()),
    };

    // --- Native 3D mesh / light compilation (three_d) ---
    let mut compiled_mesh: Option<std::sync::Arc<crate::three_d::CompiledMesh>> = None;
    let mut compiled_light: Option<std::sync::Arc<crate::three_d::CompiledLight>> = None;
    if kind == ObjectKind::Mesh {
        match &ast.mesh {
            Some(mesh_ast) => {
                check_extra_fields(
                    &mesh_ast.extra,
                    mode,
                    obj_loc.clone().with_property("mesh"),
                    report,
                );
                if let Some(mat) = &mesh_ast.material {
                    check_extra_fields(
                        &mat.extra,
                        mode,
                        obj_loc.clone().with_property("mesh.material"),
                        report,
                    );
                }
                match crate::three_d::compile_mesh(mesh_ast, fill, palette) {
                    Ok(m) => compiled_mesh = Some(std::sync::Arc::new(m)),
                    Err(msg) => report.push(Diagnostic::mode_based(
                        mode,
                        "E113",
                        format!("invalid mesh on object '{}': {msg}", ast.id),
                        obj_loc.clone().with_property("mesh"),
                    )),
                }
            }
            None => report.push(Diagnostic::mode_based(
                mode,
                "E113",
                format!("mesh object '{}' requires a `mesh:` block", ast.id),
                obj_loc.clone().with_property("mesh"),
            )),
        }
    } else if let Some(mesh_ast) = &ast.mesh {
        check_extra_fields(
            &mesh_ast.extra,
            mode,
            obj_loc.clone().with_property("mesh"),
            report,
        );
        report.push(Diagnostic::mode_based(
            mode,
            "E113",
            format!(
                "`mesh` has no effect on object '{}' of type '{}'; use type: mesh",
                ast.id, ast.kind
            ),
            obj_loc.clone().with_property("mesh"),
        ));
    }
    if kind == ObjectKind::Light {
        match &ast.light {
            Some(light_ast) => {
                check_extra_fields(
                    &light_ast.extra,
                    mode,
                    obj_loc.clone().with_property("light"),
                    report,
                );
                match crate::three_d::compile_light(light_ast, palette) {
                    Ok(l) => compiled_light = Some(std::sync::Arc::new(l)),
                    Err(msg) => report.push(Diagnostic::mode_based(
                        mode,
                        "E113",
                        format!("invalid light on object '{}': {msg}", ast.id),
                        obj_loc.clone().with_property("light"),
                    )),
                }
            }
            None => report.push(Diagnostic::mode_based(
                mode,
                "E113",
                format!("light object '{}' requires a `light:` block", ast.id),
                obj_loc.clone().with_property("light"),
            )),
        }
    } else if let Some(light_ast) = &ast.light {
        check_extra_fields(
            &light_ast.extra,
            mode,
            obj_loc.clone().with_property("light"),
            report,
        );
        report.push(Diagnostic::mode_based(
            mode,
            "E113",
            format!(
                "`light` has no effect on object '{}' of type '{}'; use type: light",
                ast.id, ast.kind
            ),
            obj_loc.clone().with_property("light"),
        ));
    }

    CompiledObject {
        id: ast.id.clone(),
        kind,
        name: ast.name.clone(),
        parent_id: item.parent_id.clone(),
        visible,
        effective_visible: parent_visible && visible,
        is_child: item.parent_id.is_some(),
        size_authored: ast.size.is_some(),
        blend_mode: match &ast.blend_mode {
            Some(b) => match BlendMode::parse(b) {
                Ok(m) => m,
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E044",
                        msg,
                        obj_loc.clone().with_property("blend_mode"),
                    ));
                    BlendMode::Normal
                }
            },
            None => BlendMode::Normal,
        },
        transform,
        style: CompiledStyle {
            fill,
            color,
            stroke,
            stroke_width,
            fill_paint,
            strokes,
            font_size,
            font_path,
            font_fallback_paths,
            font_weight: resolved_font_weight,
            align,
            letter_spacing,
            line_height,
            wrap,
            max_width,
        },
        text: compiled_text,
        asset_id: resolved_asset_id,
        image_path,
        shape_path,
        fill_rule,
        clip_path,
        trims,
        spans: compiled_spans,
        reveal,
        text_path,
        text_path_offset,
        sprite: compiled_sprite,
        sequence: compiled_sequence,
        animations,
        animation_tracks,
        effects,
        mesh: compiled_mesh,
        light: compiled_light,
    }
}

fn anim_val_to_prop(
    val: &AnimValueAst,
    palette: &BTreeMap<String, RgbaColor>,
) -> Option<PropertyValue> {
    match val {
        AnimValueAst::Scalar(s) => Some(PropertyValue::Scalar(*s)),
        AnimValueAst::Vec2(v) => Some(PropertyValue::Vec2(*v)),
        AnimValueAst::Vec3(v) => Some(PropertyValue::Vec3(*v)),
        AnimValueAst::ColorOrStr(s) => {
            if let Some(tok) = s.trim().strip_prefix('$') {
                palette.get(tok).copied().map(PropertyValue::Color)
            } else if let Ok(c) = RgbaColor::parse(s) {
                Some(PropertyValue::Color(c))
            } else if let Ok(n) = s.trim().parse::<f64>() {
                Some(PropertyValue::Scalar(n))
            } else {
                // SVG path data: lets `path` animations morph between real
                // shapes (mouth openings, expression changes).
                svg_string_to_path_points(s).map(PropertyValue::Path)
            }
        }
    }
}

/// Parse SVG path data into a closed/open [`PathPoints`] set, resampled to a
/// canonical point count so shapes with different control-point counts morph
/// smoothly. Uses arc-length sampling so morphs stay proportional.
fn svg_string_to_path_points(s: &str) -> Option<crate::animation::types::PathPoints> {
    let trimmed = s.trim();
    if !(trimmed.starts_with('M') || trimmed.starts_with('m')) {
        return None;
    }
    let path = crate::graphics::path::parse_svg_path(trimmed).ok()?;
    let subs = path.flatten(0.25);
    let first = subs.first()?;
    // 64 samples is enough to capture mouth/eyelid curvature while staying
    // cheap to interpolate across keyframes.
    let points = first.resample(64);
    Some(crate::animation::types::PathPoints {
        points,
        closed: first.closed,
    })
}

#[allow(clippy::too_many_arguments)]
fn compile_font_registry(
    faces: &[FontFaceAst],
    assets: &BTreeMap<String, CompiledAsset>,
    project_dir: &Path,
    comp_dir: &Path,
    file: &Path,
    comp_id: Option<&str>,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Vec<CompiledFontFace> {
    let mut out: Vec<CompiledFontFace> = Vec::new();
    for face in faces {
        let mut loc = DiagnosticLocation::default()
            .with_file(file)
            .with_property(format!("fonts.{}", face.family));
        if let Some(cid) = comp_id {
            loc = loc.with_composition(cid);
        }
        check_extra_fields(&face.extra, mode, loc.clone(), report);
        let path_opt = if let Some(asset_id) = &face.asset {
            match assets.get(asset_id) {
                Some(a) => Some(a.resolved_path.clone()),
                None => {
                    report.push(Diagnostic::error(
                        "E082",
                        format!(
                            "font face '{}' references unknown asset '{asset_id}'",
                            face.family
                        ),
                        loc.clone().with_property("asset"),
                    ));
                    None
                }
            }
        } else if let Some(src) = &face.src {
            resolve_asset_or_path(
                src,
                assets,
                project_dir,
                comp_dir,
                &loc.clone().with_property("src"),
                mode,
                report,
            )
        } else {
            report.push(Diagnostic::error(
                "E082",
                format!("font face '{}' requires `src` or `asset`", face.family),
                loc.clone(),
            ));
            None
        };
        let Some(path) = path_opt else { continue };
        if out.iter().any(|f: &CompiledFontFace| {
            f.family.eq_ignore_ascii_case(&face.family)
                && f.weight == face.weight
                && f.style.eq_ignore_ascii_case(&face.style)
        }) {
            report.push(Diagnostic::error(
                "E087",
                format!(
                    "duplicate font face (family '{}', weight {}, style '{}')",
                    face.family, face.weight, face.style
                ),
                loc,
            ));
            continue;
        }
        out.push(CompiledFontFace {
            family: face.family.clone(),
            weight: face.weight,
            style: face.style.clone(),
            path,
        });
    }
    out
}

fn resolve_font_face<'a>(
    registry: &'a [CompiledFontFace],
    family: &str,
    weight: Option<f32>,
) -> Option<&'a CompiledFontFace> {
    let want = weight.unwrap_or(400.0);
    registry
        .iter()
        .filter(|f| f.family.eq_ignore_ascii_case(family))
        .min_by_key(|f| {
            let weight_diff = (f.weight as f32 - want).abs() as i64 * 10;
            let style_penalty = if f.style.eq_ignore_ascii_case("normal") {
                0
            } else {
                1
            };
            weight_diff + style_penalty
        })
}

fn compile_gradient_paint(
    ast: &GradientAst,
    size: [f64; 2],
    palette: &BTreeMap<String, RgbaColor>,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<Paint> {
    check_extra_fields(
        &ast.extra,
        mode,
        loc.clone().with_property("gradient"),
        report,
    );
    let kind = ast.kind.trim().to_ascii_lowercase();
    if kind != "linear" && kind != "radial" {
        report.push(Diagnostic::mode_based(
            mode,
            "E081",
            format!("unsupported gradient type '{kind}'; expected linear or radial"),
            loc.clone().with_property("gradient.type"),
        ));
        return None;
    }
    if ast.stops.len() < 2 {
        report.push(Diagnostic::mode_based(
            mode,
            "E081",
            format!(
                "gradient requires at least 2 stops (got {})",
                ast.stops.len()
            ),
            loc.clone().with_property("gradient.stops"),
        ));
        if ast.stops.is_empty() {
            return None;
        }
    }
    let mut stops: Vec<PaintStop> = Vec::new();
    for stop in &ast.stops {
        let stop_loc = loc.clone().with_property("gradient.stops");
        check_extra_fields(&stop.extra, mode, stop_loc.clone(), report);
        if !stop.offset.is_finite() || !(0.0..=1.0).contains(&stop.offset) {
            report.push(Diagnostic::mode_based(
                mode,
                "E081",
                format!("gradient stop offset {} is outside 0.0..=1.0", stop.offset),
                stop_loc.clone().with_property("offset"),
            ));
        }
        if let Some(color) = resolve_color(
            &stop.color,
            palette,
            stop_loc.with_property("color"),
            mode,
            report,
        ) {
            stops.push(PaintStop {
                offset: stop.offset.clamp(0.0, 1.0),
                color,
            });
        }
    }
    if stops.is_empty() {
        return None;
    }
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    let spread = match &ast.spread {
        Some(s) => match Spread::parse(s) {
            Ok(v) => v,
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E081",
                    msg,
                    loc.clone().with_property("gradient.spread"),
                ));
                Spread::Pad
            }
        },
        None => Spread::Pad,
    };
    let (w, h) = (size[0], size[1]);
    if kind == "radial" {
        let center = ast
            .center
            .map(|c| c.resolve(w.max(1.0), h.max(1.0)))
            .unwrap_or([w / 2.0, h / 2.0]);
        let mut radius = ast
            .radius
            .map(|r| r.resolve(w.min(h).max(1.0)))
            .unwrap_or(w.min(h) / 2.0);
        if !radius.is_finite() || radius <= 0.0 {
            report.push(Diagnostic::mode_based(
                mode,
                "E081",
                format!("radial gradient radius ({radius}) must be positive"),
                loc.clone().with_property("gradient.radius"),
            ));
            radius = (w.min(h) / 2.0).max(1.0);
        }
        Some(Paint::RadialGradient {
            center,
            radius,
            stops,
            spread,
        })
    } else {
        let from = ast
            .from
            .map(|c| c.resolve(w.max(1.0), h.max(1.0)))
            .unwrap_or([0.0, 0.0]);
        let to = ast
            .to
            .map(|c| c.resolve(w.max(1.0), h.max(1.0)))
            .unwrap_or([w.max(1.0), 0.0]);
        Some(Paint::LinearGradient {
            from,
            to,
            stops,
            spread,
        })
    }
}

fn compile_pattern_paint(
    ast: &PatternAst,
    size: [f64; 2],
    palette: &BTreeMap<String, RgbaColor>,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<Paint> {
    check_extra_fields(
        &ast.extra,
        mode,
        loc.clone().with_property("pattern"),
        report,
    );
    let kind = ast.kind.trim().to_ascii_lowercase();
    if kind != "checker" && kind != "stripes" {
        report.push(Diagnostic::mode_based(
            mode,
            "E086",
            format!("unsupported pattern type '{kind}'; expected checker or stripes"),
            loc.clone().with_property("pattern.type"),
        ));
        return None;
    }
    let color_a = match ast.color_a.as_deref() {
        Some(c) => resolve_color(
            c,
            palette,
            loc.clone().with_property("pattern.color_a"),
            mode,
            report,
        )
        .unwrap_or(RgbaColor::new(0, 0, 0, 255)),
        None => {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                "pattern requires `color_a`".to_string(),
                loc.clone().with_property("pattern.color_a"),
            ));
            RgbaColor::new(0, 0, 0, 255)
        }
    };
    let color_b = match ast.color_b.as_deref() {
        Some(c) => resolve_color(
            c,
            palette,
            loc.clone().with_property("pattern.color_b"),
            mode,
            report,
        )
        .unwrap_or(RgbaColor::new(255, 255, 255, 255)),
        None => {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                "pattern requires `color_b`".to_string(),
                loc.clone().with_property("pattern.color_b"),
            ));
            RgbaColor::new(255, 255, 255, 255)
        }
    };
    let offset = ast
        .offset
        .map(|c| c.resolve(size[0].max(1.0), size[1].max(1.0)))
        .unwrap_or([0.0, 0.0]);
    if kind == "stripes" {
        let period = ast.period.or(ast.cell).unwrap_or(16.0);
        if !period.is_finite() || period <= 0.0 {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                format!("stripes pattern period ({period}) must be positive"),
                loc.clone().with_property("pattern.period"),
            ));
            return None;
        }
        let duty = ast.duty.unwrap_or(0.5);
        if !duty.is_finite() || !(0.0..=1.0).contains(&duty) {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                format!("stripes pattern duty ({duty}) must be within 0.0..=1.0"),
                loc.clone().with_property("pattern.duty"),
            ));
        }
        Some(Paint::StripesPattern {
            period,
            duty: duty.clamp(0.0, 1.0),
            angle_deg: ast.angle.unwrap_or(0.0),
            color_a,
            color_b,
            offset,
        })
    } else {
        let cell = ast.cell.unwrap_or(16.0);
        if !cell.is_finite() || cell <= 0.0 {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                format!("checker pattern cell ({cell}) must be positive"),
                loc.clone().with_property("pattern.cell"),
            ));
            return None;
        }
        Some(Paint::CheckerPattern {
            cell,
            color_a,
            color_b,
            offset,
        })
    }
}

fn compile_fill_paint(
    ast: &ObjectAst,
    size: [f64; 2],
    palette: &BTreeMap<String, RgbaColor>,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<Paint> {
    let gradient_paint = ast
        .style
        .gradient
        .as_ref()
        .and_then(|g| compile_gradient_paint(g, size, palette, loc, mode, report));
    let pattern_paint = ast
        .style
        .pattern
        .as_ref()
        .and_then(|p| compile_pattern_paint(p, size, palette, loc, mode, report));
    if gradient_paint.is_some() && pattern_paint.is_some() {
        report.push(Diagnostic::mode_based(
            mode,
            "E081",
            "object sets both `style.gradient` and `style.pattern`; gradient wins".to_string(),
            loc.clone(),
        ));
    }
    if let Some(g) = gradient_paint {
        return Some(g);
    }
    if let Some(p) = pattern_paint {
        return Some(p);
    }
    // Solid fill is represented by the legacy `fill` field; expose it as a
    // paint too so the renderer has a single source of truth, but only when
    // an explicit fill was authored/inherited (handled by caller fallback).
    None
}

#[allow(clippy::too_many_arguments)]
fn compile_strokes(
    ast: &ObjectAst,
    size: [f64; 2],
    palette: &BTreeMap<String, RgbaColor>,
    legacy_stroke: Option<RgbaColor>,
    legacy_stroke_width: Option<f32>,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Vec<StrokePaint> {
    let min_size = size[0].min(size[1]).max(1.0);
    let parse_cap = |s: &Option<String>, report: &mut DiagnosticReport| -> LineCap {
        match s {
            Some(v) => match LineCap::parse(v) {
                Ok(c) => c,
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E086",
                        msg,
                        loc.clone().with_property("style.cap"),
                    ));
                    LineCap::Butt
                }
            },
            None => LineCap::Butt,
        }
    };
    let parse_join = |s: &Option<String>, report: &mut DiagnosticReport| -> LineJoin {
        match s {
            Some(v) => match LineJoin::parse(v) {
                Ok(j) => j,
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E086",
                        msg,
                        loc.clone().with_property("style.join"),
                    ));
                    LineJoin::Miter
                }
            },
            None => LineJoin::Miter,
        }
    };

    if !ast.style.strokes.is_empty() {
        let mut out = Vec::new();
        for (idx, st) in ast.style.strokes.iter().enumerate() {
            let s_loc = loc.clone().with_property(format!("style.strokes.{idx}"));
            check_extra_fields(&st.extra, mode, s_loc.clone(), report);
            let paint = if let Some(g) = &st.gradient {
                compile_gradient_paint(g, size, palette, &s_loc, mode, report)
                    .unwrap_or(Paint::Solid(RgbaColor::new(0, 0, 0, 255)))
            } else if let Some(c) = st.color.as_deref() {
                let resolved = resolve_color(
                    c,
                    palette,
                    s_loc.clone().with_property("color"),
                    mode,
                    report,
                );
                match resolved {
                    Some(col) => Paint::Solid(col),
                    None => Paint::Solid(RgbaColor::new(0, 0, 0, 255)),
                }
            } else {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E086",
                    format!("stroke #{idx} requires `color` or `gradient`"),
                    s_loc.clone(),
                ));
                Paint::Solid(RgbaColor::new(0, 0, 0, 255))
            };
            let width = st.width.map(|w| w.resolve(min_size)).unwrap_or(1.0);
            if !width.is_finite() || width < 0.0 {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E086",
                    format!("stroke #{idx} width ({width}) must be non-negative"),
                    s_loc.clone().with_property("width"),
                ));
            }
            let dash: Vec<f64> = st
                .dash
                .iter()
                .map(|d| d.resolve(min_size))
                .filter(|d| d.is_finite() && *d >= 0.0)
                .collect();
            out.push(StrokePaint {
                paint,
                width: width.clamp(0.0, f64::MAX),
                dash,
                dash_offset: st.dash_offset.map(|d| d.resolve(min_size)).unwrap_or(0.0),
                cap: parse_cap(&st.cap, report),
                join: parse_join(&st.join, report),
                miter_limit: st.miter_limit.unwrap_or(4.0).max(1.0),
            });
        }
        return out;
    }

    let has_style_extras = !ast.style.dash.is_empty()
        || ast.style.dash_offset.is_some()
        || ast.style.cap.is_some()
        || ast.style.join.is_some();
    if legacy_stroke.is_none() {
        if has_style_extras {
            report.push(Diagnostic::mode_based(
                mode,
                "E086",
                "style dash/cap/join set without a `style.stroke` color".to_string(),
                loc.clone().with_property("style.stroke"),
            ));
        }
        return Vec::new();
    }
    let dash: Vec<f64> = ast
        .style
        .dash
        .iter()
        .map(|d| d.resolve(min_size))
        .filter(|d| d.is_finite() && *d >= 0.0)
        .collect();
    vec![StrokePaint {
        paint: Paint::Solid(legacy_stroke.unwrap()),
        width: legacy_stroke_width.unwrap_or(1.0) as f64,
        dash,
        dash_offset: ast
            .style
            .dash_offset
            .map(|d| d.resolve(min_size))
            .unwrap_or(0.0),
        cap: parse_cap(&ast.style.cap, report),
        join: parse_join(&ast.style.join, report),
        miter_limit: ast.style.miter_limit.unwrap_or(4.0).max(1.0),
    }]
}

#[allow(clippy::too_many_arguments)]
fn build_shape_path(
    ast: &ObjectAst,
    kind: &ObjectKind,
    size: [f64; 2],
    ref_w: f64,
    ref_h: f64,
    image_path: &Option<PathBuf>,
    obj_loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<GPath> {
    let (w, h) = (size[0].max(0.0), size[1].max(0.0));
    let cx = w / 2.0;
    let cy = h / 2.0;
    let outer = (w.min(h) / 2.0).max(0.0);
    let resolve_vertices = |verts: &[Coord2]| -> Vec<[f64; 2]> {
        verts.iter().map(|v| v.resolve(ref_w, ref_h)).collect()
    };

    // Parametric / explicit base geometry.
    let mut base: Option<GPath> = match kind {
        ObjectKind::Rect => {
            let cr = ast
                .corner_radius
                .or(ast.radius)
                .map(|r| r.resolve(w.min(h).max(1.0)))
                .unwrap_or(0.0);
            Some(GPath::rect(0.0, 0.0, w, h, cr))
        }
        ObjectKind::RoundedRect => {
            let cr = ast
                .corner_radius
                .or(ast.radius)
                .map(|r| r.resolve(w.min(h).max(1.0)))
                .unwrap_or(w.min(h) / 8.0);
            Some(GPath::rect(0.0, 0.0, w, h, cr))
        }
        ObjectKind::Circle => {
            let r = ast
                .radius
                .map(|r| r.resolve(w.min(h).max(1.0)))
                .unwrap_or(outer);
            Some(GPath::circle(cx, cy, r.max(0.0)))
        }
        ObjectKind::Ellipse => Some(GPath::ellipse(cx, cy, w / 2.0, h / 2.0)),
        ObjectKind::Line => {
            if ast.vertices.len() >= 2 {
                Some(GPath::polyline(
                    &resolve_vertices(&ast.vertices),
                    ast.closed.unwrap_or(false),
                ))
            } else {
                Some(GPath::polyline(&[[0.0, h / 2.0], [w, h / 2.0]], false))
            }
        }
        ObjectKind::Polygon => {
            if !ast.vertices.is_empty() {
                if ast.vertices.len() < 3 {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E083",
                        format!(
                            "polygon object '{}' requires at least 3 vertices (got {})",
                            ast.id,
                            ast.vertices.len()
                        ),
                        obj_loc.clone().with_property("vertices"),
                    ));
                }
                Some(GPath::polyline(
                    &resolve_vertices(&ast.vertices),
                    ast.closed.unwrap_or(true),
                ))
            } else {
                let sides = ast.sides.unwrap_or(6);
                if sides < 3 {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E083",
                        format!(
                            "polygon object '{}' requires sides >= 3 (got {sides})",
                            ast.id
                        ),
                        obj_loc.clone().with_property("sides"),
                    ));
                }
                Some(GPath::regular_polygon(cx, cy, outer, sides.max(3), 0.0))
            }
        }
        ObjectKind::Star => {
            let points = ast.star_points.unwrap_or(5);
            if points < 2 {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E083",
                    format!(
                        "star object '{}' requires star_points >= 2 (got {points})",
                        ast.id
                    ),
                    obj_loc.clone().with_property("star_points"),
                ));
            }
            let inner = ast
                .inner_radius
                .map(|r| r.resolve(w.min(h).max(1.0)))
                .unwrap_or(outer * 0.5);
            Some(GPath::star(cx, cy, outer, inner, points.max(2), 0.0))
        }
        ObjectKind::Path => {
            if !ast.vertices.is_empty() {
                Some(GPath::polyline(
                    &resolve_vertices(&ast.vertices),
                    ast.closed.unwrap_or(false),
                ))
            } else {
                None
            }
        }
        ObjectKind::Svg => None, // filled below (inline `path:` or document)
        _ => None,
    };

    // Explicit SVG path data overrides parametric geometry.
    if let Some(path_data) = &ast.path {
        if *kind == ObjectKind::Svg {
            // Inline SVG *path* data (not a document) on an svg object.
            match crate::graphics::path::parse_svg_path(path_data) {
                Ok(p) => base = Some(p),
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E080",
                        format!("invalid path data on svg object '{}': {msg}", ast.id),
                        obj_loc.clone().with_property("path"),
                    ));
                }
            }
        } else {
            match crate::graphics::path::parse_svg_path(path_data) {
                Ok(p) => base = Some(p),
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E080",
                        format!("invalid path data on object '{}': {msg}", ast.id),
                        obj_loc.clone().with_property("path"),
                    ));
                }
            }
        }
    }

    // SVG document objects load their shapes from the asset file.
    if *kind == ObjectKind::Svg && ast.path.is_none() {
        match image_path {
            Some(file) => match std::fs::read_to_string(file) {
                Ok(text) => match crate::graphics::svg_document::parse_svg_document(&text) {
                    Ok(doc) => {
                        if !doc.skipped_elements.is_empty() {
                            report.push(Diagnostic::mode_based(
                                mode,
                                "E088",
                                format!(
                                    "svg object '{}' skipped unsupported element(s): {}",
                                    ast.id,
                                    doc.skipped_elements.join(", ")
                                ),
                                obj_loc.clone().with_property("src"),
                            ));
                        }
                        let mapped = crate::graphics::svg_document::apply_view_box(
                            &doc.paths,
                            doc.view_box,
                            w,
                            h,
                        );
                        let mut combined = GPath::new();
                        for p in mapped {
                            combined.segments.extend(p.segments);
                        }
                        base = Some(combined);
                    }
                    Err(msg) => {
                        report.push(Diagnostic::mode_based(
                            mode,
                            "E080",
                            format!("invalid SVG document for object '{}': {msg}", ast.id),
                            obj_loc.clone().with_property("src"),
                        ));
                    }
                },
                Err(e) => {
                    report.push(Diagnostic::error(
                        "E080",
                        format!(
                            "failed to read svg file '{}' for object '{}': {e}",
                            file.display(),
                            ast.id
                        ),
                        obj_loc.clone().with_property("src"),
                    ));
                }
            },
            None => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E083",
                    format!(
                        "svg object '{}' requires `path` (inline SVG path data), `asset`, or `src`",
                        ast.id
                    ),
                    obj_loc.clone(),
                ));
            }
        }
    }

    if *kind == ObjectKind::Path && base.is_none() && ast.path.is_none() {
        report.push(Diagnostic::mode_based(
            mode,
            "E083",
            format!(
                "path object '{}' requires `path` (SVG path data) or `vertices`",
                ast.id
            ),
            obj_loc.clone(),
        ));
    }

    // Static path morphing (baked at compile time).
    if let Some(morph_data) = &ast.morph_path {
        let amount = ast.morph.unwrap_or(0.5);
        if !amount.is_finite() || !(0.0..=1.0).contains(&amount) {
            report.push(Diagnostic::mode_based(
                mode,
                "E085",
                format!(
                    "morph amount ({amount}) on object '{}' must be within 0.0..=1.0",
                    ast.id
                ),
                obj_loc.clone().with_property("morph"),
            ));
        }
        match (
            base.as_ref(),
            crate::graphics::path::parse_svg_path(morph_data),
        ) {
            (Some(base_path), Ok(target)) => {
                match base_path.morph_to(&target, amount.clamp(0.0, 1.0)) {
                    Ok(morphed) => base = Some(morphed),
                    Err(msg) => {
                        report.push(Diagnostic::mode_based(
                            mode,
                            "E085",
                            format!("morph on object '{}' failed: {msg}", ast.id),
                            obj_loc.clone().with_property("morph_path"),
                        ));
                    }
                }
            }
            (None, _) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E085",
                    format!(
                        "morph_path on object '{}' requires a base shape (`path`, `vertices`, or a parametric type)",
                        ast.id
                    ),
                    obj_loc.clone().with_property("morph_path"),
                ));
            }
            (Some(_), Err(msg)) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E080",
                    format!("invalid morph_path on object '{}': {msg}", ast.id),
                    obj_loc.clone().with_property("morph_path"),
                ));
            }
        }
    } else if ast.morph.is_some() {
        report.push(Diagnostic::mode_based(
            mode,
            "E085",
            format!("`morph` on object '{}' requires `morph_path`", ast.id),
            obj_loc.clone().with_property("morph"),
        ));
    }

    base
}

fn resolve_asset_or_path(
    val: &str,
    assets: &BTreeMap<String, CompiledAsset>,
    project_dir: &Path,
    comp_dir: &Path,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<PathBuf> {
    if let Some(asset_id) = val.strip_prefix('@') {
        if let Some(a) = assets.get(asset_id) {
            return Some(a.resolved_path.clone());
        }
        report.push(Diagnostic::error(
            "E023",
            format!("unknown asset reference '@{asset_id}'"),
            loc.clone(),
        ));
        return None;
    }

    let proj_candidate = project_dir.join(val);
    if proj_candidate.exists() {
        return Some(proj_candidate);
    }
    let comp_candidate = comp_dir.join(val);
    if comp_candidate.exists() {
        return Some(comp_candidate);
    }

    report.push(Diagnostic::mode_based(
        mode,
        "E020",
        format!("referenced file '{}' not found", proj_candidate.display()),
        loc.clone(),
    ));
    Some(proj_candidate)
}

fn resolve_color(
    val: &str,
    palette: &BTreeMap<String, RgbaColor>,
    loc: DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<RgbaColor> {
    let trimmed = val.trim();
    if let Some(token) = trimmed.strip_prefix('$') {
        if let Some(c) = palette.get(token) {
            return Some(*c);
        }
        report.push(
            Diagnostic::error(
                "E009",
                format!("unknown palette color token '${token}'"),
                loc,
            )
            .with_hint("Define the token under `color.palette`."),
        );
        return None;
    }
    match RgbaColor::parse(trimmed) {
        Ok(c) => Some(c),
        Err(msg) => {
            report.push(Diagnostic::mode_based(mode, "E009", msg, loc));
            None
        }
    }
}

fn resolve_opacity(
    val: Option<OpacityValue>,
    default_val: f32,
    loc: DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> f32 {
    match val {
        None => default_val,
        Some(op) => {
            if !op.is_in_range() {
                report.push(
                    Diagnostic::mode_based(
                        mode,
                        "E055",
                        format!(
                            "opacity {} is out of range (expected 0.0..=1.0 or 0%..=100%)",
                            op.to_unit()
                        ),
                        loc,
                    )
                    .with_hint("Clamp opacity to [0.0, 1.0]."),
                );
            }
            (op.to_unit() as f32).clamp(0.0, 1.0)
        }
    }
}

fn merge_defaults(base: &DefaultsAst, overlay: Option<&DefaultsAst>) -> DefaultsAst {
    let Some(ov) = overlay else {
        return base.clone();
    };
    DefaultsAst {
        font: ov.font.clone().or_else(|| base.font.clone()),
        font_family: ov.font_family.clone().or_else(|| base.font_family.clone()),
        font_weight: ov.font_weight.or(base.font_weight),
        font_size: ov.font_size.or(base.font_size),
        color: ov.color.clone().or_else(|| base.color.clone()),
        fill: ov.fill.clone().or_else(|| base.fill.clone()),
        opacity: ov.opacity.or(base.opacity),
        anchor: ov.anchor.or(base.anchor),
        pivot: ov.pivot.or(base.pivot),
        extra: BTreeMap::new(),
    }
}

fn check_extra_fields(
    extra: &BTreeMap<String, serde_yaml::Value>,
    mode: ValidationMode,
    loc: DiagnosticLocation,
    report: &mut DiagnosticReport,
) {
    for key in extra.keys() {
        report.push(Diagnostic::mode_based(
            mode,
            "E002",
            format!("unknown property '{key}'"),
            loc.clone().with_property(key),
        ));
    }
}

/// Reject animation mistakes that would otherwise be silently ignored at render
/// time: unknown preset, property or easing, and expressions that cannot run.
fn check_animation(
    a: &AnimationAst,
    mode: ValidationMode,
    loc: &DiagnosticLocation,
    report: &mut DiagnosticReport,
) {
    let mut push = |code: &'static str, message: String| {
        report.push(Diagnostic::mode_based(mode, code, message, loc.clone()));
    };

    if let Some(name) = &a.preset {
        // A preset replaces the property/keyframe fields, so only it is checked.
        if AnimationPreset::parse(name, a.amount).is_none() {
            push("E116", format!("unknown animation preset '{name}'"));
        }
        return;
    }

    if let PropertyId::Custom(key) = PropertyId::parse(&a.property) {
        if !a
            .property
            .trim()
            .to_ascii_lowercase()
            .starts_with("custom.")
        {
            push(
                "E115",
                format!(
                    "unknown animation property '{key}' (prefix with 'custom.' if intentional)"
                ),
            );
        }
    }

    for easing in std::iter::once(&a.easing).chain(a.keyframes.iter().map(|k| &k.easing)) {
        if InterpolationMode::try_parse(easing).is_none() {
            push("E114", format!("unknown easing '{easing}'"));
        }
    }

    if let Some(expr) = &a.expression {
        let mut ctx = ExpressionContext::default();
        for name in [
            "time",
            "t",
            "duration",
            "progress",
            "fps",
            "frame",
            "iteration",
            "value",
        ] {
            ctx.set(name, 0.0);
        }
        ctx.merge_audio_channels(&AudioChannels::default());
        if let Err(error) = eval_expression_str(expr, &ctx) {
            push("E117", format!("invalid expression: {error}"));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_timeline(
    ast: &TimelineAst,
    default_timebase: Timebase,
    default_duration_seconds: f64,
    palette: &BTreeMap<String, RgbaColor>,
    compositions: &[CompiledComposition],
    declared_timeline_ids: &HashSet<String>,
    project_assets: &BTreeMap<String, CompiledAsset>,
    file: &Path,
    owner_composition: Option<&str>,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> CompiledTimeline {
    let mut tl_loc = DiagnosticLocation::default()
        .with_file(file)
        .with_property(format!("timeline[{}]", ast.id));
    if let Some(cid) = owner_composition {
        tl_loc = tl_loc.with_composition(cid);
    }
    check_extra_fields(&ast.extra, mode, tl_loc.clone(), report);

    let timebase = if let Some(tb_str) = &ast.timebase {
        match Timebase::parse_str(tb_str) {
            Ok(tb) => tb,
            Err(msg) => {
                report.push(Diagnostic::error(
                    "E062",
                    msg,
                    tl_loc.clone().with_property("timebase"),
                ));
                default_timebase
            }
        }
    } else if let Some(fps) = ast.fps {
        match Timebase::from_fps(fps) {
            Ok(tb) => tb,
            Err(msg) => {
                report.push(Diagnostic::error(
                    "E062",
                    msg,
                    tl_loc.clone().with_property("fps"),
                ));
                default_timebase
            }
        }
    } else {
        default_timebase
    };

    let fps = timebase.fps();

    let loop_mode = match &ast.loop_mode {
        Some(m) => match LoopMode::parse(m) {
            Ok(lm) => lm,
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E063",
                    msg,
                    tl_loc.clone().with_property("loop_mode"),
                ));
                LoopMode::None
            }
        },
        None => LoopMode::None,
    };

    let background = ast.background.as_deref().and_then(|bg| {
        resolve_color(
            bg,
            palette,
            tl_loc.clone().with_property("background"),
            mode,
            report,
        )
    });

    // Compile tracks
    let mut seen_track_ids = HashSet::new();
    let mut seen_clip_ids = HashSet::new();
    let mut compiled_tracks = Vec::new();
    let mut max_clip_end = 0.0_f64;

    for (t_idx, track_ast) in ast.tracks.iter().enumerate() {
        let track_loc = tl_loc
            .clone()
            .with_property(format!("tracks[{}]", track_ast.id));
        check_extra_fields(&track_ast.extra, mode, track_loc.clone(), report);
        if !seen_track_ids.insert(track_ast.id.clone()) {
            report.push(Diagnostic::error(
                "E064",
                format!(
                    "duplicate track id '{}' in timeline '{}'",
                    track_ast.id, ast.id
                ),
                track_loc,
            ));
            continue;
        }

        let track_opacity = resolve_opacity(
            track_ast.opacity,
            1.0,
            track_loc.clone().with_property("opacity"),
            mode,
            report,
        );
        let track_blend = match &track_ast.blend_mode {
            Some(b) => match BlendMode::parse(b) {
                Ok(m) => m,
                Err(msg) => {
                    report.push(Diagnostic::mode_based(
                        mode,
                        "E044",
                        msg,
                        track_loc.clone().with_property("blend_mode"),
                    ));
                    BlendMode::Normal
                }
            },
            None => BlendMode::Normal,
        };

        let mut compiled_clips = Vec::new();
        for (c_idx, clip_ast) in track_ast.clips.iter().enumerate() {
            let clip_loc = track_loc
                .clone()
                .with_property(format!("clips[{}]", clip_ast.id));
            check_extra_fields(&clip_ast.extra, mode, clip_loc.clone(), report);

            if !seen_clip_ids.insert(clip_ast.id.clone()) {
                report.push(Diagnostic::error(
                    "E065",
                    format!(
                        "duplicate clip id '{}' in timeline '{}'",
                        clip_ast.id, ast.id
                    ),
                    clip_loc,
                ));
                continue;
            }

            if let Some(compiled_clip) = compile_clip(
                clip_ast,
                c_idx,
                fps,
                palette,
                compositions,
                declared_timeline_ids,
                project_assets,
                &clip_loc,
                mode,
                report,
            ) {
                max_clip_end = max_clip_end.max(compiled_clip.end_seconds());
                compiled_clips.push(compiled_clip);
            }
        }

        compiled_tracks.push(CompiledTrack {
            id: track_ast.id.clone(),
            name: track_ast
                .name
                .clone()
                .unwrap_or_else(|| track_ast.id.clone()),
            order: track_ast.order.unwrap_or(t_idx as i32),
            declaration_index: t_idx,
            visible: track_ast.visible.unwrap_or(true),
            muted: track_ast.muted.unwrap_or(false),
            locked: track_ast.locked.unwrap_or(false),
            opacity: track_opacity,
            blend_mode: track_blend,
            layer_id: track_ast.layer.clone(),
            clips: compiled_clips,
        });
    }

    compiled_tracks.sort_by_key(|t| (t.order, t.declaration_index));

    let duration_seconds = ast
        .duration
        .map(|d| d.resolve_seconds(fps))
        .unwrap_or_else(|| {
            if max_clip_end > 0.0 {
                max_clip_end
            } else {
                default_duration_seconds
            }
        });
    if !duration_seconds.is_finite() || duration_seconds < 0.0 {
        report.push(Diagnostic::error(
            "E006",
            format!("timeline '{}' duration must be non-negative", ast.id),
            tl_loc.clone().with_property("duration"),
        ));
    }
    let duration_seconds = duration_seconds.max(0.0);

    let range = compile_time_range(
        ast.range.as_ref(),
        0.0,
        duration_seconds,
        fps,
        &tl_loc.clone().with_property("range"),
        mode,
        report,
    );

    let work_area = compile_time_range(
        ast.work_area.as_ref(),
        range.start_seconds,
        range.end_seconds,
        fps,
        &tl_loc.clone().with_property("work_area"),
        mode,
        report,
    );

    // Compile markers
    let mut seen_marker_ids = HashSet::new();
    let mut markers = Vec::new();
    for m_ast in &ast.markers {
        let m_loc = tl_loc
            .clone()
            .with_property(format!("markers[{}]", m_ast.id));
        check_extra_fields(&m_ast.extra, mode, m_loc.clone(), report);
        if !seen_marker_ids.insert(m_ast.id.clone()) {
            report.push(Diagnostic::error(
                "E068",
                format!(
                    "duplicate marker id '{}' in timeline '{}'",
                    m_ast.id, ast.id
                ),
                m_loc,
            ));
            continue;
        }
        let time_seconds = m_ast.time.resolve_seconds(fps).max(0.0);
        let dur_seconds = m_ast
            .duration
            .map(|d| d.resolve_seconds(fps).max(0.0))
            .unwrap_or(0.0);
        let color = m_ast.color.as_deref().and_then(|c| {
            resolve_color(
                c,
                palette,
                m_loc.clone().with_property("color"),
                mode,
                report,
            )
        });
        markers.push(CompiledMarker {
            id: m_ast.id.clone(),
            name: m_ast.name.clone().unwrap_or_else(|| m_ast.id.clone()),
            time_seconds,
            duration_seconds: dur_seconds,
            color,
            metadata: m_ast.metadata.clone(),
        });
    }
    markers.sort_by(|a, b| a.time_seconds.total_cmp(&b.time_seconds));

    // Compile events
    let mut seen_event_ids = HashSet::new();
    let mut events = Vec::new();
    for e_ast in &ast.events {
        let e_loc = tl_loc
            .clone()
            .with_property(format!("events[{}]", e_ast.id));
        check_extra_fields(&e_ast.extra, mode, e_loc.clone(), report);
        if !seen_event_ids.insert(e_ast.id.clone()) {
            report.push(Diagnostic::error(
                "E069",
                format!("duplicate event id '{}' in timeline '{}'", e_ast.id, ast.id),
                e_loc,
            ));
            continue;
        }
        events.push(CompiledTimelineEvent {
            id: e_ast.id.clone(),
            name: e_ast.name.clone(),
            time_seconds: e_ast.time.resolve_seconds(fps).max(0.0),
            payload: e_ast.payload.clone(),
        });
    }
    events.sort_by(|a, b| a.time_seconds.total_cmp(&b.time_seconds));

    CompiledTimeline {
        id: ast.id.clone(),
        name: ast.name.clone().unwrap_or_else(|| ast.id.clone()),
        timebase,
        duration_seconds,
        range,
        work_area,
        loop_mode,
        reverse: ast.reverse.unwrap_or(false),
        background,
        tracks: compiled_tracks,
        markers,
        events,
    }
}

fn compile_time_range(
    ast: Option<&TimeRangeAst>,
    default_start: f64,
    default_end: f64,
    fps: f64,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> TimeRange {
    if let Some(r) = ast {
        check_extra_fields(&r.extra, mode, loc.clone(), report);
        let s = r.start.resolve_seconds(fps);
        let e = r.end.resolve_seconds(fps);
        match TimeRange::new(s, e) {
            Ok(tr) => tr,
            Err(msg) => {
                report.push(Diagnostic::error("E067", msg, loc.clone()));
                TimeRange {
                    start_seconds: default_start,
                    end_seconds: default_end.max(default_start),
                }
            }
        }
    } else {
        TimeRange {
            start_seconds: default_start,
            end_seconds: default_end.max(default_start),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compile_clip(
    ast: &ClipAst,
    declaration_index: usize,
    fps: f64,
    palette: &BTreeMap<String, RgbaColor>,
    compositions: &[CompiledComposition],
    declared_timeline_ids: &HashSet<String>,
    project_assets: &BTreeMap<String, CompiledAsset>,
    loc: &DiagnosticLocation,
    mode: ValidationMode,
    report: &mut DiagnosticReport,
) -> Option<CompiledClip> {
    // Resolve clip source
    let (source, natural_duration) =
        if let (Some(comp_id), Some(layer_id)) = (&ast.composition, &ast.layer) {
            if let Some(comp) = compositions.iter().find(|c| &c.id == comp_id) {
                if !comp.layers.iter().any(|l| &l.id == layer_id) {
                    report.push(Diagnostic::error(
                        "E066",
                        format!(
                            "clip '{}' references unknown layer '{}' in composition '{}'",
                            ast.id, layer_id, comp_id
                        ),
                        loc.clone().with_property("layer"),
                    ));
                }
                (
                    ClipSource::Layer {
                        composition_id: comp_id.clone(),
                        layer_id: layer_id.clone(),
                    },
                    Some(comp.duration_seconds),
                )
            } else {
                report.push(Diagnostic::error(
                    "E066",
                    format!(
                        "clip '{}' references unknown composition '{}'",
                        ast.id, comp_id
                    ),
                    loc.clone().with_property("composition"),
                ));
                return None;
            }
        } else if let Some(comp_id) = &ast.composition {
            if let Some(comp) = compositions.iter().find(|c| &c.id == comp_id) {
                (
                    ClipSource::Composition {
                        id: comp_id.clone(),
                    },
                    Some(comp.duration_seconds),
                )
            } else {
                report.push(Diagnostic::error(
                    "E066",
                    format!(
                        "clip '{}' references unknown composition '{}'",
                        ast.id, comp_id
                    ),
                    loc.clone().with_property("composition"),
                ));
                return None;
            }
        } else if let Some(tl_id) = &ast.timeline {
            if !declared_timeline_ids.contains(tl_id) {
                report.push(Diagnostic::error(
                    "E066",
                    format!("clip '{}' references unknown timeline '{}'", ast.id, tl_id),
                    loc.clone().with_property("timeline"),
                ));
                return None;
            }
            (ClipSource::Timeline { id: tl_id.clone() }, None)
        } else if let Some(asset_id) = &ast.asset {
            if !project_assets.contains_key(asset_id) {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E023",
                    format!("clip '{}' references unknown asset '{}'", ast.id, asset_id),
                    loc.clone().with_property("asset"),
                ));
            }
            (
                ClipSource::Asset {
                    id: asset_id.clone(),
                },
                None,
            )
        } else if let Some(color_str) = &ast.color {
            let color = resolve_color(
                color_str,
                palette,
                loc.clone().with_property("color"),
                mode,
                report,
            )
            .unwrap_or(RgbaColor::new(0, 0, 0, 255));
            (ClipSource::Solid { color }, None)
        } else {
            report.push(Diagnostic::error(
                "E066",
                format!(
                    "clip '{}' must specify one of `composition`, `timeline`, `asset`, or `color`",
                    ast.id
                ),
                loc.clone(),
            ));
            return None;
        };

    let start_seconds = ast.start.resolve_seconds(fps);
    if !start_seconds.is_finite() || start_seconds < 0.0 {
        report.push(Diagnostic::error(
            "E067",
            format!("clip '{}' start ({start_seconds}) must be >= 0", ast.id),
            loc.clone().with_property("start"),
        ));
    }
    let start_seconds = start_seconds.max(0.0);

    let trim_start = ast
        .trim_start
        .map(|t| t.resolve_seconds(fps).max(0.0))
        .unwrap_or(0.0);
    let trim_end = ast
        .trim_end
        .map(|t| t.resolve_seconds(fps).max(0.0))
        .unwrap_or(0.0);

    let base_offset = ast
        .offset
        .or(ast.in_point)
        .map(|t| t.resolve_seconds(fps).max(0.0))
        .unwrap_or(0.0);
    let offset_seconds = base_offset + trim_start;

    let source_out_seconds = ast.out_point.map(|t| t.resolve_seconds(fps).max(0.0));

    let speed = ast.speed.unwrap_or(1.0);
    if !speed.is_finite() || speed == 0.0 {
        report.push(Diagnostic::error(
            "E067",
            format!(
                "clip '{}' speed/time_scale must be non-zero and finite",
                ast.id
            ),
            loc.clone().with_property("speed"),
        ));
    }
    let speed = if speed.is_finite() && speed != 0.0 {
        speed
    } else {
        1.0
    };

    let duration_seconds = match (ast.duration, ast.end) {
        (Some(d), _) => d.resolve_seconds(fps),
        (None, Some(e)) => e.resolve_seconds(fps) - start_seconds,
        (None, None) => {
            let src_span = source_out_seconds
                .map(|o| (o - offset_seconds).max(0.0))
                .or(natural_duration)
                .unwrap_or(1.0);
            ((src_span - trim_start - trim_end) / speed.abs()).max(0.0)
        }
    };

    if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
        report.push(Diagnostic::error(
            "E067",
            format!(
                "clip '{}' duration ({duration_seconds:.4}s) must be positive",
                ast.id
            ),
            loc.clone().with_property("duration"),
        ));
    }

    let opacity = resolve_opacity(
        ast.opacity,
        1.0,
        loc.clone().with_property("opacity"),
        mode,
        report,
    );

    let blend_mode = match &ast.blend_mode {
        Some(b) => match BlendMode::parse(b) {
            Ok(m) => Some(m),
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E044",
                    msg,
                    loc.clone().with_property("blend_mode"),
                ));
                None
            }
        },
        None => None,
    };

    let loop_mode = match &ast.loop_mode {
        Some(m) => match LoopMode::parse(m) {
            Ok(lm) => lm,
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E063",
                    msg,
                    loc.clone().with_property("loop_mode"),
                ));
                LoopMode::None
            }
        },
        None => LoopMode::None,
    };

    let freeze_frame_seconds = ast.freeze_frame.map(|t| t.resolve_seconds(fps).max(0.0));

    let mut freeze_ranges = Vec::new();
    for fr in &ast.freeze_ranges {
        check_extra_fields(
            &fr.extra,
            mode,
            loc.clone().with_property("freeze_ranges"),
            report,
        );
        freeze_ranges.push(FreezeRange {
            at_seconds: fr.at.resolve_seconds(fps).max(0.0),
            duration_seconds: fr.duration.resolve_seconds(fps).max(0.0),
            source_time_seconds: fr.source_time.map(|t| t.resolve_seconds(fps).max(0.0)),
        });
    }

    let mut time_remap = Vec::new();
    for kf in &ast.time_remap {
        check_extra_fields(
            &kf.extra,
            mode,
            loc.clone().with_property("time_remap"),
            report,
        );
        let easing = match RemapEasing::parse(&kf.easing) {
            Ok(e) => e,
            Err(msg) => {
                report.push(Diagnostic::mode_based(
                    mode,
                    "E063",
                    msg,
                    loc.clone().with_property("time_remap.easing"),
                ));
                RemapEasing::Linear
            }
        };
        time_remap.push(TimeRemapKeyframe {
            at_seconds: kf.at.resolve_seconds(fps).max(0.0),
            source_time_seconds: kf.source_time.resolve_seconds(fps).max(0.0),
            easing,
        });
    }
    time_remap.sort_by(|a, b| a.at_seconds.total_cmp(&b.at_seconds));

    Some(CompiledClip {
        id: ast.id.clone(),
        name: ast.name.clone().unwrap_or_else(|| ast.id.clone()),
        source,
        start_seconds,
        duration_seconds: duration_seconds.max(0.0),
        offset_seconds,
        source_out_seconds,
        source_duration_seconds: natural_duration,
        trim_start_seconds: trim_start,
        trim_end_seconds: trim_end,
        order: ast.order.unwrap_or(declaration_index as i32),
        declaration_index,
        visible: ast.visible.unwrap_or(true),
        opacity,
        blend_mode,
        speed,
        reverse: ast.reverse.unwrap_or(false),
        loop_mode,
        loop_count: ast.loop_count,
        freeze_frame_seconds,
        freeze_ranges,
        time_remap,
    })
}

fn detect_timeline_cycles(
    timelines: &[CompiledTimeline],
    compositions: &[CompiledComposition],
    file: &Path,
    report: &mut DiagnosticReport,
) {
    // Nodes are "tl:<id>" and "comp:<id>"
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();

    for tl in timelines {
        let key = format!("tl:{}", tl.id);
        let entry = adj.entry(key).or_default();
        for track in &tl.tracks {
            for clip in &track.clips {
                match &clip.source {
                    ClipSource::Timeline { id } => entry.push(format!("tl:{id}")),
                    ClipSource::Composition { id }
                    | ClipSource::Layer {
                        composition_id: id, ..
                    } => entry.push(format!("comp:{id}")),
                    _ => {}
                }
            }
        }
    }

    for comp in compositions {
        let key = format!("comp:{}", comp.id);
        let entry = adj.entry(key).or_default();
        if let Some(tl) = &comp.timeline {
            for track in &tl.tracks {
                for clip in &track.clips {
                    match &clip.source {
                        ClipSource::Timeline { id } => entry.push(format!("tl:{id}")),
                        ClipSource::Composition { id }
                        | ClipSource::Layer {
                            composition_id: id, ..
                        } => entry.push(format!("comp:{id}")),
                        _ => {}
                    }
                }
            }
        }
    }

    let mut state: HashMap<String, u8> = HashMap::new();
    let keys: Vec<String> = adj.keys().cloned().collect();
    for k in keys {
        if state.get(&k).copied().unwrap_or(0) == 0 {
            dfs_cycle(&k, &adj, &mut state, file, report);
        }
    }
}

fn dfs_cycle(
    node: &str,
    adj: &HashMap<String, Vec<String>>,
    state: &mut HashMap<String, u8>,
    file: &Path,
    report: &mut DiagnosticReport,
) {
    state.insert(node.to_string(), 1);
    if let Some(neighbors) = adj.get(node) {
        for next in neighbors {
            match state.get(next.as_str()).copied().unwrap_or(0) {
                0 => dfs_cycle(next, adj, state, file, report),
                1 => {
                    report.push(Diagnostic::error(
                        "E070",
                        format!(
                            "cyclic timeline/composition reference detected: '{node}' -> '{next}'"
                        ),
                        DiagnosticLocation::default().with_file(file),
                    ));
                }
                _ => {}
            }
        }
    }
    state.insert(node.to_string(), 2);
}
