//! Lint / audit passes over a compiled project: missing assets, static
//! scenes, text overflow, title-safe areas, off-screen objects, WCAG contrast
//! for text-only scenes, and timeline clip overlaps.

use crate::lang::ir::{CompiledComposition, CompiledObject, CompiledProject, ObjectKind};
use crate::lang::units::RgbaColor;
use crate::timeline::ClipSource;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: String,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

impl Finding {
    fn error(
        code: &str,
        message: impl Into<String>,
        target: Option<String>,
        suggestion: Option<&str>,
    ) -> Self {
        Self {
            severity: "error".into(),
            code: code.into(),
            message: message.into(),
            target,
            suggestion: suggestion.map(str::to_string),
        }
    }
    fn warning(
        code: &str,
        message: impl Into<String>,
        target: Option<String>,
        suggestion: Option<&str>,
    ) -> Self {
        Self {
            severity: "warning".into(),
            code: code.into(),
            message: message.into(),
            target,
            suggestion: suggestion.map(str::to_string),
        }
    }
    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }
    pub fn is_warning(&self) -> bool {
        self.severity == "warning"
    }
}

/// Structured lint report (used by both text and `--json` output).
#[derive(Debug, Clone, Serialize)]
pub struct LintReport {
    pub findings: Vec<Finding>,
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
}

impl LintReport {
    pub fn from_findings(findings: Vec<Finding>) -> Self {
        let errors = findings.iter().filter(|f| f.is_error()).count();
        let warnings = findings.iter().filter(|f| f.is_warning()).count();
        let info = findings.len() - errors - warnings;
        Self {
            findings,
            errors,
            warnings,
            info,
        }
    }
    pub fn has_errors(&self) -> bool {
        self.errors > 0
    }
}

/// Resolve the first frame path of a `%0Nd` image-sequence pattern.
fn sequence_first_frame_exists(src: &str, start: u32) -> bool {
    let Some(percent) = src.find('%') else {
        return false;
    };
    let rest = &src[percent + 1..];
    let digits_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    let after = &rest[digits_len..];
    if !after.starts_with('d') {
        return false;
    }
    let width: usize = rest[..digits_len].parse().unwrap_or(0);
    let formatted = if width > 0 {
        format!("{start:0width$}")
    } else {
        start.to_string()
    };
    let path = format!("{}{}{}", &src[..percent], formatted, &after[1..]);
    std::path::Path::new(&path).exists()
}

fn srgb_to_linear(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance.
pub fn relative_luminance(color: RgbaColor) -> f64 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

/// WCAG contrast ratio between two opaque colors (1.0 .. 21.0).
pub fn contrast_ratio(a: RgbaColor, b: RgbaColor) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn is_drawable(obj: &CompiledObject) -> bool {
    !matches!(
        obj.kind,
        ObjectKind::Group
            | ObjectKind::Null
            | ObjectKind::Custom(_)
            | ObjectKind::Mesh
            | ObjectKind::Light
    )
}

fn object_bbox(obj: &CompiledObject) -> Option<(f64, f64, f64, f64)> {
    if !is_drawable(obj) || !obj.visible || !obj.effective_visible {
        return None;
    }
    let t = &obj.transform;
    // Rotated objects need corner projection; skip them to avoid false
    // positives from the axis-aligned approximation.
    if t.world_rotation_deg.abs() > 1e-3 {
        return None;
    }
    let sx = t.world_scale[0].abs() as f64;
    let sy = t.world_scale[1].abs() as f64;
    if sx <= 1e-6 || sy <= 1e-6 {
        return None;
    }
    let w = t.size[0] as f64 * sx;
    let h = t.size[1] as f64 * sy;
    // `anchor` is resolved to pixels in the object's local space, so scale it
    // by the world scale rather than multiplying by the box size again.
    let x0 = t.world_position[0] as f64 - t.anchor[0] as f64 * sx;
    let y0 = t.world_position[1] as f64 - t.anchor[1] as f64 * sy;
    Some((x0, y0, x0 + w, y0 + h))
}

fn composition_has_motion(comp: &CompiledComposition) -> bool {
    let objects_motion = comp
        .layers
        .iter()
        .flat_map(|l| l.objects.iter())
        .any(|o| !o.animation_tracks.is_empty() || !o.animations.is_empty());
    let camera_motion = comp
        .camera
        .as_ref()
        .map(|c| !c.tracks.is_empty())
        .unwrap_or(false);
    let effects_motion = !comp.effects.effects.is_empty() || !comp.effects.animated.is_empty();
    let characters_motion =
        !comp.characters.rigs.is_empty() || !comp.characters.characters.is_empty();
    let physics_motion = !comp.physics.bodies.is_empty()
        || !comp.physics.emitters.is_empty()
        || !comp.physics.joints.is_empty();
    objects_motion
        || camera_motion
        || effects_motion
        || characters_motion
        || physics_motion
        || comp.audio_react.is_some()
        || comp.timeline.is_some()
}

fn lint_composition(comp: &CompiledComposition, findings: &mut Vec<Finding>) {
    let width = comp.width as f64;
    let height = comp.height as f64;

    if !composition_has_motion(comp) && comp.duration_seconds >= 3.0 {
        findings.push(Finding::warning(
            "sweep_static",
            format!(
                "composition '{}' runs for {:.1}s with no visible motion",
                comp.id, comp.duration_seconds
            ),
            Some(format!("composition:{}", comp.id)),
            Some("Add an animation, a camera track, physics or shorten the composition."),
        ));
    }

    let mut visible_drawables = 0usize;
    let mut non_text_visible = 0usize;
    let objects: Vec<&CompiledObject> = comp.layers.iter().flat_map(|l| l.objects.iter()).collect();
    for obj in &objects {
        if is_drawable(obj) && obj.visible && obj.effective_visible {
            visible_drawables += 1;
            if obj.kind != ObjectKind::Text {
                non_text_visible += 1;
            }
        }
    }
    if visible_drawables == 0 && comp.timeline.is_none() {
        findings.push(Finding::warning(
            "empty_scene",
            format!("composition '{}' has no visible drawable objects", comp.id),
            Some(format!("composition:{}", comp.id)),
            Some("Add objects or check `visible: false` / `opacity: 0`."),
        ));
    }

    for obj in &objects {
        if obj.kind != ObjectKind::Text || !obj.visible || !obj.effective_visible {
            continue;
        }
        let has_font = obj.style.font_path.is_some();
        let unfonted = if obj.spans.is_empty() {
            !has_font
        } else {
            !has_font && obj.spans.iter().any(|s| s.font_path.is_none())
        };
        if unfonted {
            findings.push(Finding::warning(
                "text_no_font",
                format!(
                    "text '{}' has no font and will be skipped at render",
                    obj.id
                ),
                Some(format!("composition:{}/{}", comp.id, obj.id)),
                Some("Set style.font or project.settings.defaults.font."),
            ));
        }
    }

    let safe_x = width * 0.1;
    let safe_y = height * 0.1;
    for layer in &comp.layers {
        for obj in &layer.objects {
            let Some((x0, y0, x1, y1)) = object_bbox(obj) else {
                continue;
            };
            let target = Some(format!("composition:{}/{}", comp.id, obj.id));
            // Fully off-canvas (never visible), excluding decorative groups.
            if x1 <= 0.0 || y1 <= 0.0 || x0 >= width || y0 >= height {
                findings.push(Finding::warning(
                    "object_offscreen",
                    format!(
                        "object '{}' is completely outside the {}x{} canvas",
                        obj.id, comp.width, comp.height
                    ),
                    target.clone(),
                    Some("Move it onto the canvas or hide it until it animates in."),
                ));
                continue;
            }
            if obj.kind == ObjectKind::Text {
                if x0 < -0.5 || y0 < -0.5 || x1 > width + 0.5 || y1 > height + 0.5 {
                    findings.push(Finding::warning(
                        "text_overflow",
                        format!(
                            "text '{}' overflows the canvas (box {:.0},{:.0}..{:.0},{:.0})",
                            obj.id, x0, y0, x1, y1
                        ),
                        target.clone(),
                        Some("Move/resize the text box so glyphs stay inside the frame."),
                    ));
                } else if x0 < safe_x - 1.0
                    || y0 < safe_y - 1.0
                    || x1 > width - safe_x + 1.0
                    || y1 > height - safe_y + 1.0
                {
                    findings.push(Finding::warning(
                        "text_outside_safe_area",
                        format!(
                            "text '{}' extends outside the 80% title-safe box",
                            obj.id
                        ),
                        target.clone(),
                        Some("Move key text inside the 80% safe box, or ignore if intentional decorative type."),
                    ));
                }
            }
        }
    }

    // Conservative contrast audit: only for text-only scenes so the
    // composition background is the true backdrop.
    if visible_drawables > 0 && non_text_visible == 0 {
        let bg = comp.background;
        for obj in &objects {
            if obj.kind != ObjectKind::Text || !obj.visible || !obj.effective_visible {
                continue;
            }
            let Some(color) = obj.style.color.or(obj.style.fill) else {
                continue;
            };
            let ratio = contrast_ratio(color, bg);
            let font_size = obj.style.font_size.unwrap_or(16.0) as f64;
            let threshold = if font_size >= 32.0 { 3.0 } else { 4.5 };
            if ratio + 0.01 < threshold {
                findings.push(Finding::warning(
                    "low_contrast",
                    format!(
                        "text '{}' has contrast ratio {:.2} against the background (needs {:.1}+ for {:.0}px type)",
                        obj.id, ratio, threshold, font_size
                    ),
                    Some(format!("composition:{}/{}", comp.id, obj.id)),
                    Some("Lighten/darken the text color, or add a dark scrim behind it."),
                ));
            }
        }
    }
}

fn lint_timeline(
    project: &CompiledProject,
    timeline: &crate::timeline::CompiledTimeline,
    findings: &mut Vec<Finding>,
) {
    let target = Some(format!("timeline:{}", timeline.id));
    if timeline.duration_seconds <= 0.0 {
        findings.push(Finding::warning(
            "zero_duration_timeline",
            format!("timeline '{}' has zero duration", timeline.id),
            target.clone(),
            Some("Set a positive `duration:` on the timeline."),
        ));
    }
    // Referenced compositions must exist.
    for track in &timeline.tracks {
        let mut spans: Vec<(f64, f64, &str)> = Vec::new();
        for clip in &track.clips {
            let start = clip.start_seconds;
            let end = clip.end_seconds();
            spans.push((start, end, clip.id.as_str()));
            if let ClipSource::Composition { id } = &clip.source {
                if project.composition(Some(id)).is_none() {
                    findings.push(Finding::error(
                        "missing_clip_composition",
                        format!(
                            "clip '{}' on track '{}' references missing composition '{}'",
                            clip.id, track.id, id
                        ),
                        Some(format!("timeline:{}/{}", timeline.id, clip.id)),
                        Some("Declare the composition or fix the clip's `composition:`."),
                    ));
                }
            }
            if end <= start {
                findings.push(Finding::warning(
                    "zero_length_clip",
                    format!("clip '{}' on track '{}' has zero length", clip.id, track.id),
                    Some(format!("timeline:{}/{}", timeline.id, clip.id)),
                    Some("Give the clip a positive duration."),
                ));
            }
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in spans.windows(2) {
            let (_, a_end, a_id) = pair[0];
            let (b_start, _, b_id) = pair[1];
            if a_end > b_start + 1e-6 {
                findings.push(Finding::warning(
                    "clip_overlap",
                    format!(
                        "clips '{}' and '{}' overlap on track '{}' ({:.3}s > {:.3}s)",
                        a_id, b_id, track.id, a_end, b_start
                    ),
                    Some(format!("timeline:{}/{}", timeline.id, track.id)),
                    Some("Move or trim one of the clips; overlapping clips blend together."),
                ));
            }
        }
    }
}

/// Run every lint/audit pass. `composition`/`timeline` narrow the checks to a
/// selection; when neither is set the whole project is linted.
pub fn lint_project(
    project: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
) -> LintReport {
    let mut findings = Vec::new();

    // 1. Missing local assets.
    for (id, asset) in &project.assets {
        let remote = asset.src.starts_with("http://") || asset.src.starts_with("https://");
        let exists = if asset.resolved_path.exists() {
            true
        } else if let Some(seq) = &asset.sequence {
            // Image-sequence patterns (`frame_%04d.png`) do not exist as a
            // literal path; probe the first frame instead.
            sequence_first_frame_exists(&asset.resolved_path.to_string_lossy(), seq.start)
        } else {
            false
        };
        if !remote && !exists {
            findings.push(Finding::error(
                "missing_asset",
                format!(
                    "asset '{}' not found at {}",
                    id,
                    asset.resolved_path.display()
                ),
                Some(format!("asset:{}", id)),
                Some("Fix `src:` or place the file at the resolved path."),
            ));
        }
    }

    // 2. Compositions in scope.
    let mut comp_ids: Vec<String> = Vec::new();
    if let Some(id) = composition {
        if project.composition(Some(id)).is_some() {
            comp_ids.push(id.to_string());
        }
    } else if let Some(tl_id) = timeline {
        if let Some(tl) = project.timeline(Some(tl_id)) {
            for track in &tl.tracks {
                for clip in &track.clips {
                    if let ClipSource::Composition { id } = &clip.source {
                        if project.composition(Some(id)).is_some()
                            && !comp_ids.iter().any(|c| c == id)
                        {
                            comp_ids.push(id.clone());
                        }
                    }
                }
            }
        }
    }
    if comp_ids.is_empty() && composition.is_none() {
        comp_ids = project.compositions.iter().map(|c| c.id.clone()).collect();
    }
    for id in &comp_ids {
        if let Some(comp) = project.composition(Some(id)) {
            lint_composition(comp, &mut findings);
        }
    }

    // 3. Timelines in scope.
    let timelines: Vec<&crate::timeline::CompiledTimeline> = if let Some(tl_id) = timeline {
        project.timeline(Some(tl_id)).into_iter().collect()
    } else if let Some(comp_id) = composition {
        let _ = comp_id;
        Vec::new()
    } else {
        project.timelines.iter().collect()
    };
    for tl in timelines {
        lint_timeline(project, tl, &mut findings);
    }

    LintReport::from_findings(findings)
}

pub fn format_findings(report: &LintReport) -> String {
    let mut out = String::new();
    for f in &report.findings {
        out.push_str(&format!("{}[{}] {}", f.severity, f.code, f.message));
        out.push('\n');
        if let Some(t) = &f.target {
            out.push_str(&format!("    at: {t}\n"));
        }
        if let Some(s) = &f.suggestion {
            out.push_str(&format!("    fix: {s}\n"));
        }
    }
    out.push_str(&format!(
        "lint: {} error(s), {} warning(s), {} info\n",
        report.errors, report.warnings, report.info
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_black_white_is_21() {
        let black = RgbaColor::new(0, 0, 0, 255);
        let white = RgbaColor::new(255, 255, 255, 255);
        assert!((contrast_ratio(black, white) - 21.0).abs() < 0.05);
    }

    #[test]
    fn same_color_contrast_is_one() {
        let c = RgbaColor::new(34, 38, 50, 255);
        assert!((contrast_ratio(c, c) - 1.0).abs() < 1e-9);
    }
}
