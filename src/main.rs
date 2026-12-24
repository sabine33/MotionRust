use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use image::{DynamicImage, RgbaImage};
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::{BTreeMap, BTreeSet};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use motionrust::assets::AssetCache;
use motionrust::audit::{format_findings, lint_project};
use motionrust::blocks;
use motionrust::docs;
use motionrust::lang::units::TimeValue;
use motionrust::lang::{
    compile_project_file, migrate_yaml_text, CompileOptions, CompiledProject, ValidationMode,
};
use motionrust::media::{render_audio_timeline, MediaCache};
use motionrust::preview::{run_preview, PreviewOptions};
use motionrust::render::{
    render_composition_image, render_evaluated_timeline_image_with_media,
    render_evaluated_timeline_with_media, render_timeline_at_with_media,
};
use motionrust::timeline::TimelineEvaluator;

#[derive(Parser)]
#[command(
    name = "motionrust",
    version,
    about = "MotionRust Engine — declarative 2D motion graphics renderer"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Validate and compile the project and all referenced compositions/assets.
    Check {
        project: PathBuf,
        #[arg(long, conflicts_with = "permissive")]
        strict: bool,
        #[arg(long, conflicts_with = "strict")]
        permissive: bool,
        /// Override a project variable: --var name=value (repeatable).
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// Render one frame at a timestamp to PNG/JPEG.
    Frame {
        project: PathBuf,
        #[arg(long)]
        composition: Option<String>,
        #[arg(long, conflicts_with = "composition")]
        timeline: Option<String>,
        #[arg(long, default_value = "0s")]
        time: String,
        #[arg(long, default_value = "frame.png")]
        output: PathBuf,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// Render a complete project to PNG frames, and optionally a self-contained MP4.
    Render {
        project: PathBuf,
        #[arg(long)]
        composition: Option<String>,
        #[arg(long, conflicts_with = "composition")]
        timeline: Option<String>,
        #[arg(long)]
        output: Option<PathBuf>,
        /// Encode a self-contained MP4 in-process (pure Rust, no FFmpeg).
        #[arg(long)]
        mp4: bool,
        /// Video codec: `av1` (rav1e, default) or `h264` (rusty_h264, pure Rust).
        #[arg(long, default_value = "av1")]
        codec: String,
        /// Encoder quality preset (0=fastest, 10=best).
        #[arg(long, default_value = "8")]
        quality: u8,
        /// Encoder speed preset (0=slowest/best, 10=fastest).
        #[arg(long, default_value = "8")]
        speed: u8,
        /// Override a project variable: --var name=value (repeatable).
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
        /// Batch render: a JSON array of variable rows (or {"rows": [...]}).
        #[arg(long, value_name = "ROWS_JSON")]
        batch: Option<PathBuf>,
    },
    /// Render snapshots at chosen timestamps for visual review.
    Snapshot {
        project: PathBuf,
        #[arg(long)]
        composition: Option<String>,
        #[arg(long, conflicts_with = "composition")]
        timeline: Option<String>,
        /// Comma-separated times: `0,1.5s,3s`.
        #[arg(long)]
        at: Option<String>,
        /// Range `START,END` sampled evenly (`--samples N`, default 4).
        #[arg(long)]
        range: Option<String>,
        #[arg(long, default_value = "4")]
        samples: usize,
        /// Output directory (default `<project>/.motionrust/snapshots`).
        #[arg(long)]
        output: Option<PathBuf>,
        /// Image format: png (default) or jpg.
        #[arg(long, default_value = "png")]
        format: String,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// List keyframes per object/property; optionally render frames at them.
    Keyframes {
        project: PathBuf,
        #[arg(long)]
        composition: Option<String>,
        #[arg(long, conflicts_with = "composition")]
        timeline: Option<String>,
        #[arg(long)]
        json: bool,
        /// Also render a frame at each unique keyframe time.
        #[arg(long)]
        render: bool,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// Audit layout, contrast, static scenes, assets and timeline overlaps.
    Lint {
        project: PathBuf,
        #[arg(long)]
        composition: Option<String>,
        #[arg(long, conflicts_with = "composition")]
        timeline: Option<String>,
        #[arg(long)]
        json: bool,
        /// Treat warnings as failures.
        #[arg(long)]
        strict: bool,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// Serve a live preview viewer with scrubber/play controls.
    Preview {
        project: PathBuf,
        #[arg(long)]
        composition: Option<String>,
        #[arg(long, conflicts_with = "composition")]
        timeline: Option<String>,
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 4173)]
        port: u16,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// Print built-in documentation topics.
    Docs { topic: Option<String> },
    /// Environment and project diagnostics.
    Doctor {
        project: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// List built-in reusable blocks (components).
    Catalog {
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Write a built-in block to a file for `includes:`.
    Add {
        block: String,
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Print compiled project metadata.
    Info {
        project: PathBuf,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// List compiled project assets (id, kind, source, preload status).
    Assets {
        project: PathBuf,
        #[arg(long = "var", value_name = "KEY=VALUE")]
        vars: Vec<String>,
    },
    /// Migrate a legacy MotionScript YAML file to the latest schema version.
    Migrate {
        input: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

fn make_progress_bar(total: u64, label: &str) -> ProgressBar {
    let pb = ProgressBar::new(total);
    pb.set_style(
        ProgressStyle::with_template(
            "{prefix:>10} [{bar:40.cyan/blue}] {pos:>5}/{len:<5} {percent:>3}% {msg}",
        )
        .unwrap()
        .progress_chars("█▉▊▋▌▍▎▏ "),
    );
    pb.set_prefix(label.to_string());
    pb.enable_steady_tick(Duration::from_millis(120));
    pb
}

/// Open the in-process MP4 encoder, or explain how to enable it.
#[cfg(feature = "video")]
fn make_video_encoder(
    path: &Path,
    width: u32,
    height: u32,
    fps: f64,
    quality: u8,
    speed: u8,
    codec: motionrust::video::VideoCodec,
) -> Result<motionrust::video::VideoEncoder> {
    motionrust::video::VideoEncoder::new(
        path,
        width,
        height,
        motionrust::video::VideoSettings {
            quality,
            speed,
            fps,
        },
        codec,
    )
}

/// Encode one frame into an already-open encoder.
#[cfg(feature = "video")]
fn push_video_frame(
    encoder: &mut motionrust::video::VideoEncoder,
    image: &image::RgbaImage,
) -> Result<()> {
    encoder.push(image)
}

/// Finish the encoder, returning the frame count written.
#[cfg(feature = "video")]
fn finish_video_encoder(encoder: motionrust::video::VideoEncoder) -> Result<u64> {
    encoder.finish()
}

#[cfg(not(feature = "video"))]
fn video_feature_error() -> anyhow::Error {
    anyhow::anyhow!(
        "--mp4 requires the `video` feature: rebuild with `cargo build --release --features video`"
    )
}

#[cfg(not(feature = "video"))]
fn make_video_encoder(
    _path: &Path,
    _width: u32,
    _height: u32,
    _fps: f64,
    _quality: u8,
    _speed: u8,
    _codec: String,
) -> Result<()> {
    Err(video_feature_error())
}

#[cfg(not(feature = "video"))]
fn push_video_frame(_encoder: &mut (), _image: &image::RgbaImage) -> Result<()> {
    Err(video_feature_error())
}

#[cfg(not(feature = "video"))]
fn finish_video_encoder(_encoder: ()) -> Result<u64> {
    Err(video_feature_error())
}

fn parse_vars(pairs: &[String]) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for pair in pairs {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("invalid --var '{pair}': expected KEY=VALUE"))?;
        let key = key.trim();
        if key.is_empty() {
            bail!("invalid --var '{pair}': empty variable name");
        }
        out.insert(key.to_string(), value.to_string());
    }
    Ok(out)
}

fn compile_options(
    vars: &[String],
    mode_override: Option<ValidationMode>,
) -> Result<CompileOptions> {
    Ok(CompileOptions {
        mode_override,
        variables: parse_vars(vars)?,
    })
}

fn selected_timeline_id(
    compiled: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
) -> Option<String> {
    if let Some(tl) = timeline {
        return Some(tl.to_string());
    }
    if composition.is_none() {
        return compiled.default_timeline.clone();
    }
    None
}

fn selection_duration_fps(
    compiled: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
) -> Result<(f64, f64, String)> {
    if let Some(tl_id) = selected_timeline_id(compiled, composition, timeline) {
        let tl = compiled
            .timeline(Some(&tl_id))
            .with_context(|| format!("timeline '{tl_id}' not found"))?;
        return Ok((tl.duration_seconds.max(0.0), tl.fps().max(1.0), tl_id));
    }
    let comp = compiled.composition(composition).with_context(|| {
        format!(
            "composition '{}' not found",
            composition.unwrap_or(&compiled.default_composition)
        )
    })?;
    Ok((
        comp.duration_seconds.max(0.0),
        comp.fps.max(1.0),
        comp.id.clone(),
    ))
}

fn render_frame_image(
    project: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
    time: f64,
    asset_cache: &mut AssetCache,
    media_cache: &mut MediaCache,
) -> Result<RgbaImage> {
    if let Some(tl_id) = selected_timeline_id(project, composition, timeline) {
        let tl = project
            .timeline(Some(&tl_id))
            .with_context(|| format!("timeline '{tl_id}' not found"))?;
        let t = clamp_to_selection(time, tl.duration_seconds, tl.fps().max(1.0));
        let evaluator = TimelineEvaluator::new(project);
        let state = evaluator.evaluate_at(Some(&tl_id), t)?;
        render_evaluated_timeline_image_with_media(project, &state, asset_cache, media_cache)
    } else {
        let comp = project.composition(composition).with_context(|| {
            format!(
                "composition '{}' not found",
                composition.unwrap_or(&project.default_composition)
            )
        })?;
        let t = clamp_to_selection(time, comp.duration_seconds, comp.fps.max(1.0));
        render_composition_image(comp, t, asset_cache)
    }
}

fn clamp_to_selection(time: f64, duration: f64, fps: f64) -> f64 {
    if !time.is_finite() {
        return 0.0;
    }
    let max_t = (duration - 1.0 / fps.max(1.0)).max(0.0);
    time.clamp(0.0, max_t)
}

fn save_frame_image(image: &RgbaImage, path: &Path, format_hint: Option<&str>) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let fmt = format_hint
        .map(|s| s.to_ascii_lowercase())
        .or_else(|| {
            path.extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
        })
        .unwrap_or_else(|| "png".to_string());
    if fmt == "jpg" || fmt == "jpeg" {
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88);
        encoder
            .encode_image(&DynamicImage::ImageRgba8(image.clone()))
            .context("encoding JPEG snapshot")?;
        fs::write(path, bytes).with_context(|| format!("saving {}", path.display()))?;
    } else {
        DynamicImage::ImageRgba8(image.clone())
            .save(path)
            .with_context(|| format!("saving {}", path.display()))?;
    }
    Ok(())
}

fn parse_time_token(token: &str, fps: f64) -> Result<f64> {
    TimeValue::parse_str(token.trim())
        .map_err(|e| anyhow::anyhow!(e))
        .map(|t| t.resolve_seconds(fps))
}

fn safe_file_label(label: &str) -> String {
    label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Resolve snapshot timestamps from `--at` / `--range` / defaults.
fn resolve_snapshot_times(
    duration: f64,
    fps: f64,
    at: Option<&str>,
    range: Option<&str>,
    samples: usize,
) -> Result<Vec<f64>> {
    let max_t = (duration - 1.0 / fps.max(1.0)).max(0.0);
    let mut times: Vec<f64> = if let Some(at) = at {
        let mut out = Vec::new();
        for tok in at.split(',').filter(|s| !s.trim().is_empty()) {
            let t = parse_time_token(tok, fps)?;
            if !t.is_finite() || t < 0.0 {
                bail!("invalid snapshot time '{tok}'");
            }
            out.push(t);
        }
        out
    } else if let Some(range) = range {
        let (a, b) = range
            .split_once(',')
            .ok_or_else(|| anyhow::anyhow!("--range expects START,END"))?;
        let start = parse_time_token(a, fps)?;
        let end = parse_time_token(b, fps)?;
        let (lo, hi) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        let n = samples.max(1);
        if n == 1 {
            vec![lo + (hi - lo) * 0.5]
        } else {
            (0..n)
                .map(|i| lo + (hi - lo) * i as f64 / (n - 1) as f64)
                .collect()
        }
    } else {
        let mut out = vec![0.0, duration * 0.25, duration * 0.5, duration * 0.75, max_t];
        out.sort_by(|a, b| a.total_cmp(b));
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        out
    };
    for t in &mut times {
        *t = t.clamp(0.0, max_t);
    }
    Ok(times)
}

#[allow(clippy::too_many_arguments)]
fn run_snapshot(
    project: &CompiledProject,
    project_path: &Path,
    composition: Option<&str>,
    timeline: Option<&str>,
    at: Option<&str>,
    range: Option<&str>,
    samples: usize,
    output: Option<&Path>,
    format: &str,
    json: bool,
    default_subdir: &str,
) -> Result<Vec<PathBuf>> {
    let (duration, fps, label) = selection_duration_fps(project, composition, timeline)?;
    let times = resolve_snapshot_times(duration, fps, at, range, samples)?;
    let out_dir = output.map(PathBuf::from).unwrap_or_else(|| {
        project_path
            .parent()
            .unwrap_or(Path::new("."))
            .join(".motionrust")
            .join(default_subdir)
    });
    fs::create_dir_all(&out_dir)?;
    let ext = match format.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "jpg",
        _ => "png",
    };
    let mut asset_cache = AssetCache::new();
    let mut media_cache = MediaCache::default();
    let mut paths = Vec::new();
    for (idx, t) in times.iter().enumerate() {
        let image = render_frame_image(
            project,
            composition,
            timeline,
            *t,
            &mut asset_cache,
            &mut media_cache,
        )?;
        let path = out_dir.join(format!(
            "snapshot_{}_{:02}_t{:07.3}s.{}",
            safe_file_label(&label),
            idx,
            t,
            ext
        ));
        save_frame_image(&image, &path, Some(ext))?;
        paths.push(path);
    }
    if json {
        let rows: Vec<serde_json::Value> = paths
            .iter()
            .map(|p| serde_json::json!({ "path": p.display().to_string() }))
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows)?);
    } else {
        for p in &paths {
            println!("Wrote {}", p.display());
        }
    }
    Ok(paths)
}

#[derive(Debug, serde::Serialize)]
struct KeyframeInfo {
    composition: String,
    object: String,
    property: String,
    times: Vec<f64>,
}

fn keyframe_times_for_comp(comp: &motionrust::lang::CompiledComposition) -> Vec<KeyframeInfo> {
    let mut out = Vec::new();
    for layer in &comp.layers {
        for obj in &layer.objects {
            for track in &obj.animation_tracks {
                // Expression-only tracks compiled from `from`/`to` defaults can
                // carry a synthetic endpoint (e.g. 999s) that is not a useful
                // keyframe time; skip those unless real keyframes exist.
                let synthetic_expression_end = track.expression.is_some()
                    && track
                        .keyframes
                        .last()
                        .map(|k| k.time_seconds > 100.0)
                        .unwrap_or(false);
                if synthetic_expression_end {
                    continue;
                }
                let times: Vec<f64> = track
                    .keyframes
                    .iter()
                    .map(|kf| track.playback.delay_seconds + kf.time_seconds)
                    .collect();
                if times.is_empty() {
                    continue;
                }
                out.push(KeyframeInfo {
                    composition: comp.id.clone(),
                    object: obj.id.clone(),
                    property: track.property.canonical_name(),
                    times,
                });
            }
        }
    }
    if let Some(cam) = &comp.camera {
        for track in &cam.tracks {
            let times: Vec<f64> = track
                .keyframes
                .iter()
                .map(|kf| track.playback.delay_seconds + kf.time_seconds)
                .collect();
            if !times.is_empty() {
                out.push(KeyframeInfo {
                    composition: comp.id.clone(),
                    object: "camera".to_string(),
                    property: track.property.canonical_name(),
                    times,
                });
            }
        }
    }
    out
}

fn interpolate_output_template(
    template: &str,
    vars: &BTreeMap<String, String>,
    name: &str,
) -> Result<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(pos) = rest.find('{') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        let Some(close) = after.find('}') else {
            out.push('{');
            rest = after;
            continue;
        };
        let key = after[..close].trim();
        let value = if key == "name" || key == "id" || key == "index" {
            Some(name.to_string())
        } else {
            vars.get(key).cloned()
        };
        let Some(value) = value else {
            bail!(
                "output template placeholder '{{{key}}}' has no value (available keys: {})",
                vars.keys().cloned().collect::<Vec<_>>().join(", ")
            );
        };
        out.push_str(&value);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Render a compiled project variant (single selection) into PNG frames or MP4.
/// Returns the final video path when `mp4` is set (muxed with audio if present).
#[allow(clippy::too_many_arguments)]
fn render_compiled_variant(
    compiled: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
    out_dir: &Path,
    video_path: &Path,
    mp4: bool,
    codec: &str,
    quality: u8,
    speed: u8,
    show_progress: bool,
) -> Result<Option<PathBuf>> {
    fs::create_dir_all(out_dir)?;

    #[cfg(feature = "video")]
    let codec: motionrust::video::VideoCodec = codec
        .parse()
        .with_context(|| format!("invalid --codec '{codec}'"))?;

    let selected_timeline_id = selected_timeline_id(compiled, composition, timeline);
    let selected_timeline = if let Some(id) = &selected_timeline_id {
        Some(
            compiled
                .timeline(Some(id))
                .with_context(|| format!("timeline '{id}' not found"))?,
        )
    } else {
        None
    };

    #[cfg(feature = "video")]
    let mut encoder: Option<motionrust::video::VideoEncoder> = None;
    #[cfg(not(feature = "video"))]
    let mut encoder: Option<()> = None;

    let fps = if let Some(tl) = selected_timeline {
        let evaluator = TimelineEvaluator::new(compiled);
        let (start_f, end_f) = tl.work_area_frame_range();
        let frames = (end_f - start_f).max(0) as u64;
        let video_fps = tl.fps().max(1.0);
        if mp4 {
            if let Some(parent) = video_path.parent() {
                fs::create_dir_all(parent)?;
            }
            encoder = Some(make_video_encoder(
                video_path,
                compiled.settings.width,
                compiled.settings.height,
                video_fps,
                quality,
                speed,
                codec,
            )?);
        }
        let pb = if show_progress {
            make_progress_bar(frames, "Frames")
        } else {
            ProgressBar::hidden()
        };
        let mut asset_cache = AssetCache::new();
        let mut media_cache = MediaCache::default();
        for (i, frame_idx) in (start_f..end_f).enumerate() {
            let state = evaluator.evaluate_frame(selected_timeline_id.as_deref(), frame_idx)?;
            if let Some(enc) = encoder.as_mut() {
                let image = render_evaluated_timeline_image_with_media(
                    compiled,
                    &state,
                    &mut asset_cache,
                    &mut media_cache,
                )?;
                push_video_frame(enc, &image)?;
            } else {
                let path = out_dir.join(format!("frame_{i:06}.png"));
                render_evaluated_timeline_with_media(
                    compiled,
                    &state,
                    &mut asset_cache,
                    &mut media_cache,
                    &path,
                )?;
            }
            pb.inc(1);
        }
        pb.finish_with_message(format!("{} frames -> {}", frames, out_dir.display()));
        video_fps
    } else {
        let comp = compiled.composition(composition).with_context(|| {
            format!(
                "composition '{}' not found",
                composition.unwrap_or(&compiled.default_composition)
            )
        })?;
        let fps = comp.fps.max(1.0);
        let frames = (comp.duration_seconds * fps).ceil() as u64;
        if mp4 {
            if let Some(parent) = video_path.parent() {
                fs::create_dir_all(parent)?;
            }
            encoder = Some(make_video_encoder(
                video_path,
                comp.width,
                comp.height,
                fps,
                quality,
                speed,
                codec,
            )?);
        }
        let pb = if show_progress {
            make_progress_bar(frames, "Frames")
        } else {
            ProgressBar::hidden()
        };
        let mut asset_cache = AssetCache::new();
        for i in 0..frames {
            let time = i as f64 / fps;
            if let Some(enc) = encoder.as_mut() {
                let image = render_composition_image(comp, time, &mut asset_cache)?;
                push_video_frame(enc, &image)?;
            } else {
                let path = out_dir.join(format!("frame_{i:06}.png"));
                save_frame_image(
                    &image_from_comp(comp, time, &mut asset_cache)?,
                    &path,
                    Some("png"),
                )?;
            }
            pb.inc(1);
        }
        pb.finish_with_message(format!("{} frames -> {}", frames, out_dir.display()));
        fps
    };

    let mut final_video: Option<PathBuf> = None;
    if let Some(encoder) = encoder {
        let written = finish_video_encoder(encoder)?;
        if show_progress {
            println!(
                "Wrote {} ({} frames, {:.2}s @ {} fps)",
                video_path.display(),
                written,
                written as f64 / fps.max(1.0),
                fps.round() as u32
            );
        }
        final_video = Some(video_path.to_path_buf());
    }

    let audio_path = out_dir.join("audio_mix.wav");
    let has_audio = if let Some(tl) = selected_timeline {
        render_audio_timeline(compiled, tl, &audio_path)?
    } else {
        false
    };
    if has_audio && show_progress {
        println!(
            "Rendered synchronized audio mix to {}",
            audio_path.display()
        );
    }
    if mp4 && has_audio {
        let muxed_path = if video_path.file_name().and_then(|n| n.to_str()) == Some("final.mp4") {
            video_path.with_file_name("final_with_audio.mp4")
        } else {
            let stem = video_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("final");
            video_path.with_file_name(format!("{stem}_with_audio.mp4"))
        };
        motionrust::media::mux_audio_into_video(video_path, &audio_path, &muxed_path)?;
        if show_progress {
            println!("Wrote {}", muxed_path.display());
        }
        final_video = Some(muxed_path);
    }
    Ok(final_video)
}

fn image_from_comp(
    comp: &motionrust::lang::CompiledComposition,
    time: f64,
    asset_cache: &mut AssetCache,
) -> Result<RgbaImage> {
    render_composition_image(comp, time, asset_cache)
}

fn run_batch(args: &BatchArgs) -> Result<()> {
    let text = fs::read_to_string(&args.batch)
        .with_context(|| format!("reading batch rows {}", args.batch.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .with_context(|| format!("parsing batch rows {}", args.batch.display()))?;
    let rows = match &value {
        serde_json::Value::Array(items) => items.clone(),
        serde_json::Value::Object(obj) => match obj.get("rows") {
            Some(serde_json::Value::Array(items)) => items.clone(),
            _ => bail!("batch file must be a JSON array of rows or an object with a `rows` array"),
        },
        _ => bail!("batch file must be a JSON array of rows or an object with a `rows` array"),
    };
    if rows.is_empty() {
        bail!("batch file contains no rows");
    }
    let base_vars = parse_vars(&args.vars)?;
    let project_dir = args
        .project
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    for (idx, row) in rows.iter().enumerate() {
        let obj = row
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("batch row {} is not a JSON object", idx + 1))?;
        let mut row_vars = base_vars.clone();
        let mut row_name: Option<String> = None;
        for (key, val) in obj {
            if key == "name" || key == "id" {
                if let Some(s) = val.as_str() {
                    row_name = Some(s.to_string());
                }
            }
            if key.starts_with('_') {
                continue;
            }
            let s = match val {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Null => continue,
                other => other.to_string(),
            };
            row_vars.insert(key.clone(), s);
        }
        let raw_name = row_name.unwrap_or_else(|| format!("{:03}", idx + 1));
        let name = safe_file_label(&raw_name);
        let options = CompileOptions {
            mode_override: None,
            variables: row_vars.clone(),
        };
        let compiled = compile_or_fail(&args.project, options)?;
        if args.mp4 {
            let video_path: PathBuf = match &args.output {
                Some(o) if o.to_string_lossy().contains('{') => PathBuf::from(
                    interpolate_output_template(&o.to_string_lossy(), &row_vars, &name)?,
                ),
                Some(o) if o.is_dir() => o.join(format!("{name}.mp4")),
                Some(o) => {
                    let ext = o.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
                    let stem = o.file_stem().and_then(|s| s.to_str()).unwrap_or("final");
                    o.with_file_name(format!("{stem}_{name}.{ext}"))
                }
                None => project_dir
                    .join("output")
                    .join("batch")
                    .join(format!("{name}.mp4")),
            };
            let out_dir = video_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| project_dir.clone());
            let written = render_compiled_variant(
                &compiled,
                args.composition.as_deref(),
                args.timeline.as_deref(),
                &out_dir,
                &video_path,
                true,
                &args.codec,
                args.quality,
                args.speed,
                false,
            )?;
            println!(
                "[{}/{}] {} -> {}",
                idx + 1,
                rows.len(),
                raw_name,
                written.unwrap_or(video_path).display()
            );
        } else {
            let dir_path: PathBuf = match &args.output {
                Some(o) if o.to_string_lossy().contains('{') => PathBuf::from(
                    interpolate_output_template(&o.to_string_lossy(), &row_vars, &name)?,
                ),
                Some(o) => o.join(&name),
                None => project_dir.join("output").join("batch").join(&name),
            };
            render_compiled_variant(
                &compiled,
                args.composition.as_deref(),
                args.timeline.as_deref(),
                &dir_path,
                &dir_path.join("final.mp4"),
                false,
                &args.codec,
                args.quality,
                args.speed,
                false,
            )?;
            println!(
                "[{}/{}] {} -> {}",
                idx + 1,
                rows.len(),
                raw_name,
                dir_path.display()
            );
        }
    }
    Ok(())
}

struct BatchArgs {
    project: PathBuf,
    composition: Option<String>,
    timeline: Option<String>,
    output: Option<PathBuf>,
    mp4: bool,
    codec: String,
    quality: u8,
    speed: u8,
    vars: Vec<String>,
    batch: PathBuf,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Check {
            project,
            strict,
            permissive,
            vars,
        } => {
            let mode_override = if strict {
                Some(ValidationMode::Strict)
            } else if permissive {
                Some(ValidationMode::Permissive)
            } else {
                None
            };
            let compiled = compile_or_fail(&project, compile_options(&vars, mode_override)?)?;
            println!(
                "OK: {} ({} compositions, {} timelines, {} assets)",
                compiled.name,
                compiled.compositions.len(),
                compiled.timelines.len(),
                compiled.assets.len()
            );
        }
        Commands::Info { project, vars } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            println!(
                "Name: {}\nSchema: {} (compiled)\nCanvas: {}x{}\nFPS: {} ({})\nDuration: {:.3}s\nAssets: {}\nCompositions: {}\nTimelines: {}",
                compiled.name,
                compiled.original_schema,
                compiled.settings.width,
                compiled.settings.height,
                compiled.settings.fps,
                compiled.settings.timebase,
                compiled.settings.duration_seconds,
                compiled.assets.len(),
                compiled.compositions.len(),
                compiled.timelines.len(),
            );
            if !compiled.variables.is_empty() {
                let list: Vec<String> = compiled
                    .variables
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                println!("Variables: {}", list.join(", "));
            }
            for comp in &compiled.compositions {
                let total_objects: usize = comp.layers.iter().map(|l| l.objects.len()).sum();
                println!(
                    "  - comp {} ({}): {}x{}, {}, {:.3}s, {} layers, {} objects{}",
                    comp.id,
                    comp.name,
                    comp.width,
                    comp.height,
                    comp.timebase,
                    comp.duration_seconds,
                    comp.layers.len(),
                    total_objects,
                    if comp.camera.is_some() {
                        ", camera"
                    } else {
                        ""
                    }
                );
            }
            for tl in &compiled.timelines {
                let total_clips: usize = tl.tracks.iter().map(|t| t.clips.len()).sum();
                println!(
                    "  - timeline {} ({}): {}, {:.3}s, {} tracks, {} clips, {} markers, {} events",
                    tl.id,
                    tl.name,
                    tl.timebase,
                    tl.duration_seconds,
                    tl.tracks.len(),
                    total_clips,
                    tl.markers.len(),
                    tl.events.len()
                );
            }
        }
        Commands::Assets { project, vars } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            if compiled.assets.is_empty() {
                println!("No assets declared.");
            } else {
                println!(
                    "{:<20} {:<10} {:<10} {:<60} RESOLVED",
                    "ID", "KIND", "PRELOAD", "SOURCE"
                );
                for (id, asset) in &compiled.assets {
                    let exists = asset.resolved_path.exists();
                    println!(
                        "{:<20} {:<10} {:<10} {:<60} {}",
                        id,
                        asset.kind,
                        asset.preload,
                        asset.src,
                        if exists {
                            asset.resolved_path.display().to_string()
                        } else {
                            format!("{} (MISSING)", asset.resolved_path.display())
                        }
                    );
                }
            }
        }
        Commands::Frame {
            project,
            composition,
            timeline,
            time,
            output,
            vars,
        } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            if let Some(tl_id) =
                selected_timeline_id(&compiled, composition.as_deref(), timeline.as_deref())
            {
                let tl = compiled
                    .timeline(Some(&tl_id))
                    .with_context(|| format!("timeline '{tl_id}' not found"))?;
                let t = TimeValue::parse_str(&time)
                    .map_err(|e| anyhow::anyhow!(e))?
                    .resolve_seconds(tl.fps());
                anyhow::ensure!(t.is_finite() && t >= 0.0, "time must be non-negative");
                let mut media_cache = MediaCache::default();
                render_timeline_at_with_media(
                    &compiled,
                    Some(&tl_id),
                    t,
                    &output,
                    &mut media_cache,
                )?;
                println!("Wrote {}", output.display());
            } else {
                let comp = compiled
                    .composition(composition.as_deref())
                    .with_context(|| {
                        format!(
                            "composition '{}' not found",
                            composition
                                .as_deref()
                                .unwrap_or(&compiled.default_composition)
                        )
                    })?;
                let t = TimeValue::parse_str(&time)
                    .map_err(|e| anyhow::anyhow!(e))?
                    .resolve_seconds(comp.fps);
                anyhow::ensure!(t.is_finite() && t >= 0.0, "time must be non-negative");
                let mut asset_cache = AssetCache::new();
                let image = render_composition_image(comp, t, &mut asset_cache)?;
                save_frame_image(&image, &output, None)?;
                println!("Wrote {}", output.display());
            }
        }
        Commands::Render {
            project,
            composition,
            timeline,
            output,
            mp4,
            codec,
            quality,
            speed,
            vars,
            batch,
        } => {
            if let Some(batch_path) = batch {
                let args = BatchArgs {
                    project,
                    composition,
                    timeline,
                    output,
                    mp4,
                    codec,
                    quality,
                    speed,
                    vars,
                    batch: batch_path,
                };
                run_batch(&args)?;
                return Ok(());
            }
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            let out =
                output.unwrap_or_else(|| project.parent().unwrap_or(Path::new(".")).join("output"));
            fs::create_dir_all(&out)?;
            let video_path = out.join("final.mp4");
            render_compiled_variant(
                &compiled,
                composition.as_deref(),
                timeline.as_deref(),
                &out,
                &video_path,
                mp4,
                &codec,
                quality,
                speed,
                true,
            )?;
        }
        Commands::Snapshot {
            project,
            composition,
            timeline,
            at,
            range,
            samples,
            output,
            format,
            vars,
            json,
        } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            run_snapshot(
                &compiled,
                &project,
                composition.as_deref(),
                timeline.as_deref(),
                at.as_deref(),
                range.as_deref(),
                samples,
                output.as_deref(),
                &format,
                json,
                "snapshots",
            )?;
        }
        Commands::Keyframes {
            project,
            composition,
            timeline,
            json,
            render,
            output,
            vars,
        } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            let mut comp_ids: Vec<String> = Vec::new();
            if let Some(id) = composition.as_deref() {
                comp_ids.push(id.to_string());
            } else if let Some(tl_id) = selected_timeline_id(&compiled, None, timeline.as_deref()) {
                if let Some(tl) = compiled.timeline(Some(&tl_id)) {
                    for track in &tl.tracks {
                        for clip in &track.clips {
                            if let motionrust::timeline::ClipSource::Composition { id } =
                                &clip.source
                            {
                                if !comp_ids.contains(id) {
                                    comp_ids.push(id.clone());
                                }
                            }
                        }
                    }
                }
            } else {
                comp_ids = compiled.compositions.iter().map(|c| c.id.clone()).collect();
            }
            let mut infos: Vec<KeyframeInfo> = Vec::new();
            for id in &comp_ids {
                if let Some(comp) = compiled.composition(Some(id)) {
                    infos.extend(keyframe_times_for_comp(comp));
                }
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&infos)?);
            } else if infos.is_empty() {
                println!("No keyframes found.");
            } else {
                for info in &infos {
                    let times: Vec<String> =
                        info.times.iter().map(|t| format!("{t:.3}s")).collect();
                    println!(
                        "{}/{} .{}: {}",
                        info.composition,
                        info.object,
                        info.property,
                        times.join(", ")
                    );
                }
            }
            if render {
                let mut unique: BTreeSet<String> = BTreeSet::new();
                let mut times: Vec<f64> = Vec::new();
                for info in &infos {
                    for t in &info.times {
                        let key = format!("{:.6}", t);
                        if unique.insert(key) {
                            times.push(*t);
                        }
                    }
                }
                times.sort_by(|a, b| a.total_cmp(b));
                if times.is_empty() {
                    if !json {
                        println!("No keyframe times to render.");
                    }
                } else {
                    let at = times
                        .iter()
                        .map(|t| format!("{t:.6}s"))
                        .collect::<Vec<_>>()
                        .join(",");
                    let paths = run_snapshot(
                        &compiled,
                        &project,
                        composition.as_deref(),
                        timeline.as_deref(),
                        Some(&at),
                        None,
                        0,
                        output.as_deref(),
                        "png",
                        json,
                        "keyframes",
                    )?;
                    if !json {
                        println!("Rendered {} keyframe snapshot(s).", paths.len());
                    }
                }
            }
        }
        Commands::Lint {
            project,
            composition,
            timeline,
            json,
            strict,
            vars,
        } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            let report = lint_project(&compiled, composition.as_deref(), timeline.as_deref());
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", format_findings(&report));
            }
            if report.has_errors() {
                bail!(
                    "lint failed with {} error(s) and {} warning(s)",
                    report.errors,
                    report.warnings
                );
            }
            if strict && report.warnings > 0 {
                bail!("lint failed --strict: {} warning(s)", report.warnings);
            }
        }
        Commands::Preview {
            project,
            composition,
            timeline,
            host,
            port,
            vars,
        } => {
            let compiled = compile_or_fail(&project, compile_options(&vars, None)?)?;
            run_preview(
                compiled,
                PreviewOptions {
                    composition,
                    timeline,
                    host,
                    port,
                },
            )?;
        }
        Commands::Docs { topic } => match topic {
            Some(name) => match docs::topic(&name) {
                Some(text) => print!("{text}"),
                None => {
                    bail!("unknown docs topic '{name}'\n\n{}", docs::list_topics());
                }
            },
            None => print!("{}", docs::list_topics()),
        },
        Commands::Doctor { project, json } => {
            let mut checks: Vec<(String, String, String)> = Vec::new();
            checks.push((
                "ok".into(),
                "version".into(),
                format!("motionrust {}", env!("CARGO_PKG_VERSION")),
            ));
            checks.push((
                "ok".into(),
                "video feature".into(),
                if cfg!(feature = "video") {
                    "enabled (in-process MP4)".into()
                } else {
                    "disabled — rebuild with `cargo build --release --features video` for --mp4"
                        .into()
                },
            ));
            for tool in ["ffmpeg", "ffprobe"] {
                let found = std::process::Command::new(tool)
                    .arg("-version")
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false);
                checks.push((
                    if found { "ok".into() } else { "warn".into() },
                    tool.into(),
                    if found {
                        "found on PATH".into()
                    } else {
                        "not found on PATH (needed for video/audio decoding and audio muxing)"
                            .into()
                    },
                ));
            }
            if let Some(p) = &project {
                match compile_project_file(p, CompileOptions::default()) {
                    Ok(out) => {
                        if out.report.has_errors() || out.project.is_none() {
                            checks.push((
                                "error".into(),
                                "project".into(),
                                format!(
                                    "{} — {} error(s), {} warning(s)",
                                    p.display(),
                                    out.report.error_count(),
                                    out.report.warning_count()
                                ),
                            ));
                        } else {
                            checks.push((
                                "ok".into(),
                                "project".into(),
                                format!("{} compiles cleanly", p.display()),
                            ));
                        }
                    }
                    Err(e) => checks.push((
                        "error".into(),
                        "project".into(),
                        format!("{} — {e}", p.display()),
                    )),
                }
            }
            if json {
                let rows: Vec<serde_json::Value> = checks
                    .iter()
                    .map(|(status, name, detail)| {
                        serde_json::json!({"status": status, "name": name, "detail": detail})
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "ok": checks.iter().all(|(s, _, _)| s != "error"),
                        "checks": rows,
                    }))?
                );
            } else {
                for (status, name, detail) in &checks {
                    println!("[{status:<5}] {name:<14} {detail}");
                }
            }
        }
        Commands::Catalog { query, tag, json } => {
            let blocks = blocks::filter_blocks(query.as_deref(), tag.as_deref());
            if json {
                let rows: Vec<serde_json::Value> = blocks
                    .iter()
                    .map(|b| {
                        serde_json::json!({
                            "id": b.id,
                            "name": b.name,
                            "component": b.component,
                            "tags": b.tags,
                            "description": b.description,
                            "yaml": b.yaml,
                            "usage": blocks::usage_snippet(b),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else if blocks.is_empty() {
                println!("No blocks matched.");
            } else {
                for b in blocks {
                    println!(
                        "{:<14} {:<14} [{}]\n  {}\n  component: {}\n",
                        b.id,
                        b.name,
                        b.tags.join(", "),
                        b.description,
                        b.component
                    );
                }
            }
        }
        Commands::Add { block, output } => {
            let (path, block) = blocks::add_block(&block, output.as_deref())?;
            println!("Added block '{}' -> {}", block.id, path.display());
            println!("{}", blocks::usage_snippet(block));
        }
        Commands::Migrate { input, output } => {
            let text = fs::read_to_string(&input)
                .with_context(|| format!("reading {}", input.display()))?;
            let (migrated, notes) = migrate_yaml_text(&text)?;
            let target = output.unwrap_or(input);
            fs::write(&target, migrated)
                .with_context(|| format!("writing {}", target.display()))?;
            println!("Migrated {}", target.display());
            for note in notes {
                println!("  - {note}");
            }
        }
    }
    Ok(())
}

fn compile_or_fail(project: &Path, options: CompileOptions) -> Result<CompiledProject> {
    let output = compile_project_file(project, options)?;
    if !output.report.diagnostics.is_empty() {
        eprintln!("{}", output.report.format_all());
    }
    match output.project {
        Some(p) => Ok(p),
        None => bail!(
            "compilation failed with {} error(s) and {} warning(s)",
            output.report.error_count(),
            output.report.warning_count()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_render_mp4() {
        let cli = Cli::parse_from([
            "motionrust",
            "render",
            "project.yaml",
            "--mp4",
            "--codec",
            "h264",
            "--quality",
            "6",
            "--speed",
            "9",
        ]);
        match cli.command {
            Commands::Render {
                project,
                mp4,
                codec,
                quality,
                speed,
                ..
            } => {
                assert_eq!(project, PathBuf::from("project.yaml"));
                assert!(mp4);
                assert_eq!(codec, "h264");
                assert_eq!(quality, 6);
                assert_eq!(speed, 9);
            }
            other => panic!("expected Render, got {other:?}"),
        }
    }

    #[test]
    fn cli_parses_render_mp4_default_codec_av1() {
        let cli = Cli::parse_from(["motionrust", "render", "project.yaml", "--mp4"]);
        match cli.command {
            Commands::Render { codec, .. } => {
                assert_eq!(codec, "av1");
            }
            other => panic!("expected Render, got {other:?}"),
        }
    }

    #[test]
    fn render_json_command_is_gone() {
        assert!(Cli::try_parse_from(["motionrust", "render-json", "in.json", "out.mp4"]).is_err());
    }

    #[test]
    fn cli_parses_new_commands() {
        for args in [
            vec!["motionrust", "snapshot", "p.yaml", "--at", "0,1s", "--json"],
            vec!["motionrust", "keyframes", "p.yaml", "--render"],
            vec!["motionrust", "lint", "p.yaml", "--strict"],
            vec!["motionrust", "preview", "p.yaml", "--port", "8080"],
            vec!["motionrust", "docs", "variables"],
            vec!["motionrust", "doctor", "--json"],
            vec!["motionrust", "catalog", "--tag", "caption"],
            vec!["motionrust", "add", "title-card"],
            vec![
                "motionrust",
                "render",
                "p.yaml",
                "--batch",
                "rows.json",
                "--var",
                "a=1",
            ],
        ] {
            assert!(Cli::try_parse_from(args).is_ok());
        }
    }

    #[test]
    fn parse_vars_rejects_bad_pair() {
        assert!(parse_vars(&["noequals".to_string()]).is_err());
        let map = parse_vars(&["a=1".to_string(), "b=x=y".to_string()]).unwrap();
        assert_eq!(map.get("a").map(String::as_str), Some("1"));
        assert_eq!(map.get("b").map(String::as_str), Some("x=y"));
    }

    #[test]
    fn output_template_interpolates() {
        let mut vars = BTreeMap::new();
        vars.insert("headline".to_string(), "Hello".to_string());
        assert_eq!(
            interpolate_output_template("renders/{name}-{headline}.mp4", &vars, "row1").unwrap(),
            "renders/row1-Hello.mp4"
        );
        assert!(interpolate_output_template("renders/{missing}.mp4", &vars, "row1").is_err());
    }
}
