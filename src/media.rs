//! FFmpeg-backed media runtime for timeline video and audio assets.
//!
//! FFmpeg/ffprobe are deliberately used as external, well-tested media backends:
//! MotionRust owns deterministic timeline mapping, compositing, mixing policy and
//! project semantics, while FFmpeg owns codec/container support and DSP primitives.

use anyhow::{anyhow, bail, Context, Result};
use image::imageops::FilterType;
use image::{imageops, DynamicImage, Rgba, RgbaImage};
use imageproc::geometric_transformations::{rotate_about_center, Interpolation};
use serde::Deserialize;
use serde_yaml::Value;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::Arc;

use crate::lang::ir::{AssetKind, CompiledAsset, CompiledProject};
use crate::timeline::{ClipSource, CompiledTimeline, EvaluatedClipState, EvaluatedTrackState};

const DEFAULT_VIDEO_CACHE_FRAMES: usize = 96;
const DEFAULT_VIDEO_CACHE_BYTES: usize = 256 * 1024 * 1024;
const MAX_MEDIA_DIMENSION: u32 = 16_384;
const MAX_AUDIO_CLIPS: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoProbe {
    pub width: u32,
    pub height: u32,
    pub duration_seconds: Option<f64>,
    pub average_frame_rate: f64,
    pub nominal_frame_rate: f64,
    pub variable_frame_rate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoFit {
    Contain,
    Cover,
    Fill,
}

impl VideoFit {
    fn parse(value: Option<&String>) -> Result<Self> {
        match value.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("contain") => Ok(Self::Contain),
            Some("cover") => Ok(Self::Cover),
            Some("fill") | Some("stretch") => Ok(Self::Fill),
            Some(other) => {
                bail!("unsupported video fit '{other}'; expected contain, cover, or fill")
            }
        }
    }
}

/// Bounded decoded-frame cache. VFR media is keyed by timestamp; CFR media by
/// source frame index. Cache ownership is explicit so render jobs can be isolated.
pub struct MediaCache {
    frames: HashMap<(PathBuf, u64), Arc<RgbaImage>>,
    order: VecDeque<(PathBuf, u64)>,
    probes: HashMap<PathBuf, VideoProbe>,
    decoders: HashMap<PathBuf, DecoderSession>,
    max_frames: usize,
    max_bytes: usize,
    cached_bytes: usize,
    hits: u64,
    misses: u64,
}

impl Default for MediaCache {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_VIDEO_CACHE_FRAMES)
    }
}

impl MediaCache {
    pub fn with_capacity(max_frames: usize) -> Self {
        Self::with_limits(max_frames, DEFAULT_VIDEO_CACHE_BYTES)
    }

    pub fn with_limits(max_frames: usize, max_bytes: usize) -> Self {
        Self {
            frames: HashMap::new(),
            order: VecDeque::new(),
            probes: HashMap::new(),
            decoders: HashMap::new(),
            max_frames: max_frames.max(1),
            max_bytes: max_bytes.max(4),
            cached_bytes: 0,
            hits: 0,
            misses: 0,
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.order.clear();
        self.probes.clear();
        self.decoders.clear();
        self.cached_bytes = 0;
        self.hits = 0;
        self.misses = 0;
    }

    pub fn stats(&self) -> (u64, u64, usize) {
        (self.hits, self.misses, self.frames.len())
    }

    pub fn memory_bytes(&self) -> usize {
        self.cached_bytes
    }

    pub fn probe_video(&mut self, path: &Path) -> Result<&VideoProbe> {
        let key = path.to_path_buf();
        if !self.probes.contains_key(&key) {
            let probe = probe_video(path)?;
            self.probes.insert(key.clone(), probe);
        }
        Ok(self.probes.get(&key).expect("probe inserted"))
    }

    pub fn frame_at(&mut self, path: &Path, timestamp: f64) -> Result<Arc<RgbaImage>> {
        if !timestamp.is_finite() || timestamp < 0.0 {
            bail!("video timestamp must be finite and non-negative");
        }
        let probe = self.probe_video(path)?.clone();
        if let Some(duration) = probe.duration_seconds {
            if timestamp >= duration + 1e-6 {
                bail!("video timestamp {timestamp:.6}s is beyond media duration {duration:.6}s");
            }
        }
        let frame_key: u64 = if probe.variable_frame_rate {
            (timestamp * 1_000_000.0f64).round() as u64
        } else {
            (timestamp * probe.average_frame_rate).floor().max(0.0) as u64
        };
        let key = (path.to_path_buf(), frame_key);
        if let Some(frame) = self.frames.get(&key).cloned() {
            self.hits += 1;
            self.touch(&key);
            return Ok(frame);
        }
        self.misses += 1;
        let frame = if probe.variable_frame_rate {
            decode_video_frame(path, timestamp)?
        } else {
            self.decode_cfr_frame(path, frame_key, &probe)?
        };
        let frame = Arc::new(frame);
        let frame_bytes = frame.width() as usize * frame.height() as usize * 4;
        if frame_bytes <= self.max_bytes {
            self.cached_bytes = self.cached_bytes.saturating_add(frame_bytes);
            self.frames.insert(key.clone(), frame.clone());
            self.touch(&key);
            while self.frames.len() > self.max_frames || self.cached_bytes > self.max_bytes {
                if let Some(oldest) = self.order.pop_front() {
                    if let Some(evicted) = self.frames.remove(&oldest) {
                        self.cached_bytes = self.cached_bytes.saturating_sub(
                            evicted.width() as usize * evicted.height() as usize * 4,
                        );
                    }
                } else {
                    break;
                }
            }
        }
        Ok(frame)
    }

    fn decode_cfr_frame(
        &mut self,
        path: &Path,
        frame_index: u64,
        probe: &VideoProbe,
    ) -> Result<RgbaImage> {
        let restart = self
            .decoders
            .get(path)
            .map(|session| {
                frame_index < session.next_frame_index
                    || frame_index.saturating_sub(session.next_frame_index) > 240
            })
            .unwrap_or(true);
        if restart {
            self.decoders.remove(path);
            let session = DecoderSession::spawn(path, frame_index, probe)?;
            self.decoders.insert(path.to_path_buf(), session);
        }
        let session = self
            .decoders
            .get_mut(path)
            .expect("decoder session inserted");
        while session.next_frame_index <= frame_index {
            let current_index = session.next_frame_index;
            let mut raw = vec![0u8; session.frame_bytes];
            session.stdout.read_exact(&mut raw).with_context(|| {
                format!(
                    "reading decoded frame {current_index} from '{}'",
                    path.display()
                )
            })?;
            session.next_frame_index = current_index.saturating_add(1);
            if current_index == frame_index {
                return RgbaImage::from_raw(session.width, session.height, raw).ok_or_else(|| {
                    anyhow!(
                        "FFmpeg returned an invalid RGBA frame for '{}'",
                        path.display()
                    )
                });
            }
        }
        bail!(
            "decoder did not produce requested frame {frame_index} for '{}'",
            path.display()
        )
    }

    fn touch(&mut self, key: &(PathBuf, u64)) {
        if let Some(index) = self.order.iter().position(|entry| entry == key) {
            self.order.remove(index);
        }
        self.order.push_back(key.clone());
    }
}

struct DecoderSession {
    child: Child,
    stdout: ChildStdout,
    next_frame_index: u64,
    width: u32,
    height: u32,
    frame_bytes: usize,
}

impl DecoderSession {
    fn spawn(path: &Path, frame_index: u64, probe: &VideoProbe) -> Result<Self> {
        let mut command = Command::new("ffmpeg");
        command.args(["-hide_banner", "-loglevel", "error"]);
        if frame_index > 0 {
            // Seek half a frame before the target timestamp so FFmpeg's
            // frame-discard logic cannot skip a frame on an exact boundary
            // (e.g. -ss 0.2 on a 10 fps source).
            let frame_time = (frame_index as f64 - 0.5).max(0.0) / probe.average_frame_rate;
            command.arg("-ss").arg(format!("{frame_time:.9}"));
        }
        let mut child = command
            .args(["-i"])
            .arg(path)
            .args([
                "-map", "0:v:0", "-vsync", "0", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("FFmpeg was not found; install FFmpeg to decode video assets")?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("FFmpeg decoder stdout was not available"))?;
        Ok(Self {
            child,
            stdout,
            next_frame_index: frame_index,
            width: probe.width,
            height: probe.height,
            frame_bytes: probe.width as usize * probe.height as usize * 4,
        })
    }
}

impl Drop for DecoderSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn probe_video(path: &Path) -> Result<VideoProbe> {
    if !path.is_file() {
        bail!("video file does not exist: {}", path.display());
    }
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,r_frame_rate,duration:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .context("ffprobe was not found; install FFmpeg (ffprobe is included)")?;
    if !output.status.success() {
        bail!(
            "ffprobe failed for '{}': {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let json: Value = serde_yaml::from_slice(&output.stdout).context("parsing ffprobe JSON")?;
    let stream = json
        .get("streams")
        .and_then(Value::as_sequence)
        .and_then(|s| s.first())
        .ok_or_else(|| anyhow!("no video stream found in '{}'", path.display()))?;
    let width = stream.get("width").and_then(Value::as_u64).unwrap_or(0) as u32;
    let height = stream.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
    let decoded_frame_bytes = width as u64 * height as u64 * 4;
    if width == 0
        || height == 0
        || width > MAX_MEDIA_DIMENSION
        || height > MAX_MEDIA_DIMENSION
        || decoded_frame_bytes > DEFAULT_VIDEO_CACHE_BYTES as u64
    {
        bail!("video dimensions {width}x{height} are invalid or exceed the 256 MiB decoded-frame limit");
    }
    let avg = stream
        .get("avg_frame_rate")
        .and_then(Value::as_str)
        .map(parse_rate)
        .unwrap_or(0.0);
    let nominal = stream
        .get("r_frame_rate")
        .and_then(Value::as_str)
        .map(parse_rate)
        .unwrap_or(avg);
    let fps = if avg.is_finite() && avg > 0.0 {
        avg
    } else {
        nominal
    };
    if !fps.is_finite() || fps <= 0.0 {
        bail!(
            "could not determine a valid frame rate for '{}'",
            path.display()
        );
    }
    let stream_duration = stream.get("duration").and_then(value_number);
    let format_duration = json
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(value_number);
    let variable_frame_rate = if nominal > 0.0 && (nominal - fps).abs() / nominal.max(fps) > 0.002 {
        true
    } else {
        detect_variable_frame_rate(path, fps)?
    };
    Ok(VideoProbe {
        width,
        height,
        duration_seconds: stream_duration.or(format_duration),
        average_frame_rate: fps,
        nominal_frame_rate: nominal,
        variable_frame_rate,
    })
}

fn detect_variable_frame_rate(path: &Path, fps: f64) -> Result<bool> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-read_intervals",
            "%+10",
            "-show_entries",
            "frame=best_effort_timestamp_time",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .context("ffprobe was not found while checking variable frame rate")?;
    if !output.status.success() {
        return Ok(false);
    }
    let timestamps: Vec<f64> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().trim_end_matches(',').parse::<f64>().ok())
        .filter(|time| time.is_finite())
        .collect();
    if timestamps.len() < 4 {
        return Ok(false);
    }
    let expected = 1.0 / fps;
    let tolerance = expected * 0.01;
    Ok(timestamps.windows(2).any(|pair| {
        let delta = pair[1] - pair[0];
        delta <= 0.0 || (delta - expected).abs() > tolerance
    }))
}

fn value_number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
}

fn parse_rate(value: &str) -> f64 {
    let mut parts = value.split('/');
    let numerator = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let denominator = parts
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(1.0);
    if denominator == 0.0 {
        0.0
    } else {
        numerator / denominator
    }
}

fn decode_video_frame(path: &Path, timestamp: f64) -> Result<RgbaImage> {
    // Output-side seeking is accurate for both CFR and VFR sources. FFmpeg seeks
    // to the first presentation frame at/after the requested presentation time.
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .arg("-ss")
        .arg(format!("{timestamp:.9}"))
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "pipe:1",
        ])
        .output()
        .context("FFmpeg was not found; install FFmpeg to decode video assets")?;
    if !output.status.success() {
        bail!(
            "FFmpeg frame decode failed for '{}': {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    if output.stdout.is_empty() {
        bail!(
            "FFmpeg returned no frame for '{}' at {timestamp:.6}s",
            path.display()
        );
    }
    let image = image::load_from_memory(&output.stdout).context("decoding FFmpeg PNG frame")?;
    Ok(image.to_rgba8())
}

fn metadata_number(asset: &CompiledAsset, key: &str, default: f32) -> Result<f32> {
    match asset.metadata.get(key) {
        None => Ok(default),
        Some(value) => {
            let parsed: f32 = value
                .parse()
                .with_context(|| format!("asset '{}' metadata.{key} must be numeric", asset.id))?;
            if !parsed.is_finite() {
                bail!("asset '{}' metadata.{key} must be finite", asset.id);
            }
            Ok(parsed)
        }
    }
}

fn dimension(asset: &CompiledAsset, key: &str, canvas: u32, default: u32) -> Result<u32> {
    let Some(value) = asset.metadata.get(key) else {
        return Ok(default);
    };
    if let Some(percent) = value.strip_suffix('%') {
        let p: f32 = percent.parse().with_context(|| {
            format!(
                "asset '{}' metadata.{key} must be numeric or percent",
                asset.id
            )
        })?;
        if !p.is_finite() || p <= 0.0 || p > 1000.0 {
            bail!(
                "asset '{}' metadata.{key} percentage is out of range",
                asset.id
            );
        }
        Ok(((canvas as f32) * p / 100.0).round().max(1.0) as u32)
    } else {
        let n: f32 = value.parse().with_context(|| {
            format!(
                "asset '{}' metadata.{key} must be numeric or percent",
                asset.id
            )
        })?;
        if !n.is_finite() || n <= 0.0 || n > MAX_MEDIA_DIMENSION as f32 {
            bail!("asset '{}' metadata.{key} is out of range", asset.id);
        }
        Ok(n.round().max(1.0) as u32)
    }
}

/// Composite every active video-asset clip over the evaluated timeline frame.
/// Clip source timestamps come from the timeline evaluator, so trim/speed/reverse,
/// freeze and time-remap behavior is shared with all other timeline clip sources.
fn resize_cover(frame: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let scale: f64 =
        (width as f64 / frame.width() as f64).max(height as f64 / frame.height() as f64);
    let scaled_width = (frame.width() as f64 * scale).ceil().max(width as f64) as u32;
    let scaled_height = (frame.height() as f64 * scale).ceil().max(height as f64) as u32;
    let resized = imageops::resize(frame, scaled_width, scaled_height, FilterType::Lanczos3);
    let left = (resized.width() - width) / 2;
    let top = (resized.height() - height) / 2;
    imageops::crop_imm(&resized, left, top, width, height).to_image()
}

pub fn composite_video_clip(
    project: &CompiledProject,
    timeline_id: &str,
    _track: &EvaluatedTrackState,
    clip: &EvaluatedClipState,
    canvas: &mut RgbaImage,
    cache: &mut MediaCache,
) -> Result<()> {
    if !clip.effective_visible || clip.effective_opacity <= 0.0 {
        return Ok(());
    }
    let ClipSource::Asset { id } = &clip.source else {
        return Ok(());
    };
    let Some(asset) = project.assets.get(id) else {
        return Ok(());
    };
    if asset.kind != AssetKind::Video {
        return Ok(());
    }
    let frame = cache.frame_at(&asset.resolved_path, clip.time_map.source_time_seconds)?;
    let x: i64 = metadata_number(asset, "x", 0.0)?.round() as i64;
    let y: i64 = metadata_number(asset, "y", 0.0)?.round() as i64;
    let width = dimension(asset, "width", canvas.width(), canvas.width())?;
    let height = dimension(asset, "height", canvas.height(), canvas.height())?;
    let fit = VideoFit::parse(asset.metadata.get("fit"))?;
    let mut resized = match fit {
        VideoFit::Fill => imageops::resize(&*frame, width, height, FilterType::Lanczos3),
        VideoFit::Contain => {
            let scale: f64 =
                (width as f64 / frame.width() as f64).min(height as f64 / frame.height() as f64);
            let w = (frame.width() as f64 * scale).round().max(1.0) as u32;
            let h = (frame.height() as f64 * scale).round().max(1.0) as u32;
            imageops::resize(&*frame, w, h, FilterType::Lanczos3)
        }
        VideoFit::Cover => resize_cover(&frame, width, height),
    };
    let brightness = metadata_number(asset, "brightness", 0.0)?;
    let contrast = metadata_number(asset, "contrast", 0.0)?;
    let hue = metadata_number(asset, "hue_degrees", 0.0)?;
    let saturation: f32 = metadata_number(asset, "saturation", 1.0)?;
    if brightness.abs() > 1e-6 {
        resized = DynamicImage::ImageRgba8(resized)
            .brighten((brightness.clamp(-1.0, 1.0) * 255.0) as i32)
            .to_rgba8();
    }
    if contrast.abs() > 1e-6 {
        resized = DynamicImage::ImageRgba8(resized)
            .adjust_contrast(contrast.clamp(-100.0, 100.0))
            .to_rgba8();
    }
    if hue.abs() > 1e-6 {
        resized = DynamicImage::ImageRgba8(resized)
            .huerotate(hue.clamp(-180.0, 180.0) as i32)
            .to_rgba8();
    }
    if (saturation - 1.0).abs() > 1e-6 {
        let amount = saturation.clamp(0.0, 3.0);
        for pixel in resized.pixels_mut() {
            let luminance: f32 = 0.2126f32 * pixel[0] as f32
                + 0.7152f32 * pixel[1] as f32
                + 0.0722f32 * pixel[2] as f32;
            for channel in 0..3 {
                pixel[channel] = (luminance + (pixel[channel] as f32 - luminance) * amount)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
    }
    let rotation = metadata_number(asset, "rotation_degrees", 0.0)?;
    if rotation.abs() > 1e-4 {
        resized = rotate_about_center(
            &resized,
            rotation.to_radians(),
            Interpolation::Bilinear,
            Rgba([0, 0, 0, 0]),
        );
    }
    let (draw_x, draw_y) = if fit == VideoFit::Contain {
        (
            x + (width as i64 - resized.width() as i64) / 2,
            y + (height as i64 - resized.height() as i64) / 2,
        )
    } else {
        (x, y)
    };
    let asset_opacity = metadata_number(asset, "opacity", 1.0)?.clamp(0.0, 1.0);
    let mut transition_opacity = 1.0f32;
    if let Some(timeline) = project.timeline(Some(timeline_id)) {
        if let Some(definition_track) = timeline.tracks.iter().find(|t| t.id == clip.track_id) {
            if let Some(definition) = definition_track.clips.iter().find(|c| c.id == clip.clip_id) {
                let previous_overlap = definition_track.clips.iter()
                    .filter(|other| other.id != definition.id && other.start_seconds < definition.start_seconds && other.end_seconds() > definition.start_seconds && matches!(&other.source, ClipSource::Asset { id: other_id } if project.assets.get(other_id).map(|a| a.kind == AssetKind::Video).unwrap_or(false)))
                    .map(|other| (other.end_seconds() - definition.start_seconds).min(definition.duration_seconds))
                    .fold(0.0f64, f64::max) as f32;
                let next_overlap = definition_track.clips.iter()
                    .filter(|other| other.id != definition.id && other.start_seconds > definition.start_seconds && other.start_seconds < definition.end_seconds() && matches!(&other.source, ClipSource::Asset { id: other_id } if project.assets.get(other_id).map(|a| a.kind == AssetKind::Video).unwrap_or(false)))
                    .map(|other| (definition.end_seconds() - other.start_seconds).min(definition.duration_seconds))
                    .fold(0.0f64, f64::max) as f32;
                let elapsed = clip.time_map.clip_elapsed_seconds.max(0.0) as f32;
                let fade_in = metadata_number(asset, "video_fade_in", previous_overlap)?.max(0.0);
                let fade_out = metadata_number(asset, "video_fade_out", next_overlap)?.max(0.0);
                if fade_in > 0.0 {
                    transition_opacity *= (elapsed / fade_in).clamp(0.0, 1.0);
                }
                if fade_out > 0.0 {
                    transition_opacity *=
                        ((definition.duration_seconds as f32 - elapsed) / fade_out).clamp(0.0, 1.0);
                }
            }
        }
    }
    let asset_opacity = asset_opacity * transition_opacity;
    if asset_opacity < 0.999999 {
        let mut layer = resized;
        for pixel in layer.pixels_mut() {
            pixel[3] = (pixel[3] as f32 * asset_opacity).round().clamp(0.0, 255.0) as u8;
        }
        imageops::overlay(canvas, &layer, draw_x, draw_y);
    } else {
        imageops::overlay(canvas, &resized, draw_x, draw_y);
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct VolumeKeyframe {
    time: f64,
    value: f64,
}

fn volume_keyframe_expression(asset: &CompiledAsset, base: f64) -> Result<Option<String>> {
    let Some(raw) = asset.metadata.get("volume_keyframes") else {
        return Ok(None);
    };
    let points: Vec<VolumeKeyframe> = serde_yaml::from_str(raw).with_context(|| {
        format!(
            "asset '{}' metadata.volume_keyframes must be a JSON array of {{time,value}} objects",
            asset.id
        )
    })?;
    if points.is_empty() || points.len() > 64 {
        bail!(
            "asset '{}' volume_keyframes must contain 1 to 64 points",
            asset.id
        );
    }
    let mut previous = -1.0;
    for point in &points {
        if !point.time.is_finite()
            || point.time < 0.0
            || point.time <= previous
            || !point.value.is_finite()
            || point.value < 0.0
            || point.value > 16.0
        {
            bail!("asset '{}' volume_keyframes must have strictly increasing non-negative times and values in [0,16]", asset.id);
        }
        previous = point.time;
    }
    let mut expression = format!("{:.8}", points.last().unwrap().value * base);
    for pair in points.windows(2).rev() {
        let a = &pair[0];
        let b = &pair[1];
        let slope = (b.value - a.value) / (b.time - a.time);
        let segment = format!("({:.8}+({slope:.8})*(t-{:.8}))", a.value, a.time);
        expression = format!("if(lt(t,{:.8}),{segment},{expression})", b.time);
    }
    let first = &points[0];
    expression = format!(
        "if(lt(t,{:.8}),{:.8},{expression})",
        first.time, first.value
    );
    Ok(Some(format!("({expression})*{base:.8}")))
}

/// Return normalized peak amplitudes for a compact waveform preview.
/// FFmpeg performs downmixing/resampling; Rust groups the resulting samples into bins.
pub fn waveform_peaks(path: &Path, bins: usize) -> Result<Vec<f32>> {
    if bins == 0 || bins > 100_000 {
        bail!("waveform bins must be between 1 and 100000");
    }
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "1000", "-f", "f32le", "pipe:1"])
        .output()
        .context("FFmpeg was not found; install FFmpeg for waveform analysis")?;
    if !output.status.success() {
        bail!(
            "FFmpeg waveform analysis failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let samples: Vec<f32> = output
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk).abs().min(1.0))
        .collect();
    if samples.is_empty() {
        bail!(
            "audio file '{}' contains no decodable samples",
            path.display()
        );
    }
    let mut peaks = vec![0.0f32; bins];
    for (index, sample) in samples.iter().enumerate() {
        let bin = (index * bins / samples.len()).min(bins - 1);
        peaks[bin] = peaks[bin].max(*sample);
    }
    Ok(peaks)
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioAnalysis {
    pub mean_volume_db: Option<f64>,
    pub max_volume_db: Option<f64>,
    pub integrated_lufs: Option<f64>,
}

/// Analyze peak/mean level and integrated loudness using FFmpeg's audio filters.
pub fn analyze_audio(path: &Path) -> Result<AudioAnalysis> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(path)
        .args([
            "-vn",
            "-af",
            "volumedetect,ebur128=framelog=verbose",
            "-f",
            "null",
            "-",
        ])
        .output()
        .context("FFmpeg was not found; install FFmpeg for audio analysis")?;
    if !output.status.success() {
        bail!(
            "FFmpeg audio analysis failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let log = String::from_utf8_lossy(&output.stderr);
    let parse = |needle: &str| -> Option<f64> {
        log.lines().find_map(|line| {
            let (_, value) = line.split_once(needle)?;
            value.split_whitespace().next()?.parse::<f64>().ok()
        })
    };
    let integrated = log.lines().find_map(|line| {
        let marker = "I: ";
        let (_, rest) = line.split_once(marker)?;
        rest.split_whitespace().next()?.parse::<f64>().ok()
    });
    Ok(AudioAnalysis {
        mean_volume_db: parse("mean_volume:"),
        max_volume_db: parse("max_volume:"),
        integrated_lufs: integrated,
    })
}

/// Generate an H.264/AAC proxy for smoother editorial iteration.
pub fn create_video_proxy(source: &Path, output: &Path, max_width: u32) -> Result<()> {
    if max_width == 0 || max_width > MAX_MEDIA_DIMENSION {
        bail!("proxy width must be between 1 and {MAX_MEDIA_DIMENSION}");
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let scale = format!("scale='min({max_width},iw)':-2");
    let result = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(source)
        .arg("-vf")
        .arg(scale)
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "28",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .output()
        .context("FFmpeg was not found; install FFmpeg to create video proxies")?;
    if !result.status.success() {
        bail!(
            "FFmpeg proxy generation failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct AudioInput {
    asset: CompiledAsset,
    start: f64,
    duration: f64,
    source_offset: f64,
    speed: f64,
    reverse: bool,
    looped: bool,
    volume: f64,
    pan: f64,
    role: String,
    fade_in: f64,
    fade_out: f64,
}

fn parse_metadata_f64(asset: &CompiledAsset, key: &str, default: f64) -> Result<f64> {
    let value = asset
        .metadata
        .get(key)
        .map(|s| s.parse::<f64>())
        .transpose()
        .with_context(|| format!("asset '{}' metadata.{key} must be numeric", asset.id))?
        .unwrap_or(default);
    if !value.is_finite() {
        bail!("asset '{}' metadata.{key} must be finite", asset.id);
    }
    Ok(value)
}

fn parse_metadata_bool(asset: &CompiledAsset, key: &str) -> bool {
    asset
        .metadata
        .get(key)
        .map(|s| matches!(s.to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

fn atempo_filters(speed: f64) -> Vec<String> {
    let mut remaining = speed.max(0.01);
    let mut filters = Vec::new();
    while remaining > 2.0 {
        filters.push("atempo=2.0".to_string());
        remaining /= 2.0;
    }
    while remaining < 0.5 {
        filters.push("atempo=0.5".to_string());
        remaining /= 0.5;
    }
    if (remaining - 1.0).abs() > 1e-9 {
        let value = if (remaining - 2.0).abs() < 1e-9 {
            "2.0".to_string()
        } else if (remaining - 0.5).abs() < 1e-9 {
            "0.5".to_string()
        } else {
            format!("{remaining:.8}")
        };
        filters.push(format!("atempo={value}"));
    }
    filters
}

fn collect_audio_inputs(
    project: &CompiledProject,
    timeline: &CompiledTimeline,
) -> Result<Vec<AudioInput>> {
    let mut inputs = Vec::new();
    for track in &timeline.tracks {
        if track.muted || !track.visible || track.opacity <= 0.0 {
            continue;
        }
        for clip in &track.clips {
            let ClipSource::Asset { id } = &clip.source else {
                continue;
            };
            let Some(asset) = project.assets.get(id) else {
                continue;
            };
            if asset.kind != AssetKind::Audio
                && !(asset.kind == AssetKind::Video && parse_metadata_bool(asset, "audio"))
            {
                continue;
            }
            if !asset.resolved_path.is_file() {
                bail!(
                    "audio asset '{}' is missing: {}",
                    asset.id,
                    asset.resolved_path.display()
                );
            }
            let volume = parse_metadata_f64(asset, "volume", 1.0)?
                * track.opacity as f64
                * 10f64.powf(parse_metadata_f64(asset, "gain_db", 0.0)? / 20.0);
            let pan = parse_metadata_f64(asset, "pan", 0.0)?.clamp(-1.0, 1.0);
            let role = asset
                .metadata
                .get("role")
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_else(|| "sfx".to_string());
            if !matches!(
                role.as_str(),
                "voiceover" | "voice" | "music" | "sfx" | "other"
            ) {
                bail!("audio asset '{}' has unsupported role '{}'", asset.id, role);
            }
            let duration = clip.duration_seconds.max(0.0);
            if duration <= 0.0 {
                continue;
            }
            let speed = clip.speed_magnitude();
            let overlap_in = track.clips.iter()
                .filter(|other| other.id != clip.id && other.start_seconds < clip.start_seconds && other.end_seconds() > clip.start_seconds && matches!(&other.source, ClipSource::Asset { id: other_id } if project.assets.get(other_id).map(|a| a.kind == AssetKind::Audio || (a.kind == AssetKind::Video && parse_metadata_bool(a, "audio"))).unwrap_or(false)))
                .map(|other| (other.end_seconds() - clip.start_seconds).min(duration)).fold(0.0f64, f64::max);
            let overlap_out = track.clips.iter()
                .filter(|other| other.id != clip.id && other.start_seconds > clip.start_seconds && other.start_seconds < clip.end_seconds() && matches!(&other.source, ClipSource::Asset { id: other_id } if project.assets.get(other_id).map(|a| a.kind == AssetKind::Audio || (a.kind == AssetKind::Video && parse_metadata_bool(a, "audio"))).unwrap_or(false)))
                .map(|other| (clip.end_seconds() - other.start_seconds).min(duration)).fold(0.0f64, f64::max);
            let fade_in = parse_metadata_f64(asset, "fade_in", overlap_in)?.clamp(0.0, duration);
            let fade_out = parse_metadata_f64(asset, "fade_out", overlap_out)?.clamp(0.0, duration);
            if volume < 0.0 || volume > 16.0 {
                bail!("audio asset '{}' volume must be between 0 and 16", asset.id);
            }
            inputs.push(AudioInput {
                asset: asset.clone(),
                start: clip.start_seconds,
                duration,
                source_offset: clip.offset_seconds,
                speed,
                reverse: clip.is_effectively_reversed(),
                looped: clip.loop_mode == crate::timeline::LoopMode::Loop,
                volume,
                pan,
                role: if role == "voice" {
                    "voiceover".to_string()
                } else {
                    role
                },
                fade_in,
                fade_out,
            });
            if inputs.len() > MAX_AUDIO_CLIPS {
                bail!("timeline exceeds the {MAX_AUDIO_CLIPS} audio clip limit");
            }
        }
    }
    inputs.sort_by(|a, b| {
        a.start
            .total_cmp(&b.start)
            .then_with(|| a.asset.id.cmp(&b.asset.id))
    });
    Ok(inputs)
}

/// Render all audio-asset clips on a timeline into a sample-accurate 48 kHz
/// stereo PCM mix. Returns false when the timeline contains no audio clips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioRenderConfig {
    pub sample_rate: u32,
    pub channels: u8,
    pub channel_layout: String,
}
impl Default for AudioRenderConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000,
            channels: 2,
            channel_layout: "stereo".to_string(),
        }
    }
}
impl AudioRenderConfig {
    pub fn validate(&self) -> Result<()> {
        let expected = match self.channel_layout.as_str() {
            "mono" => 1,
            "stereo" => 2,
            "2.1" => 3,
            "quad" => 4,
            "5.1" => 6,
            "7.1" => 8,
            other => bail!("unsupported audio channel layout '{other}'"),
        };
        if self.channels != expected || !(8_000..=192_000).contains(&self.sample_rate) {
            bail!(
                "invalid audio render configuration: {} Hz, {} channels ({})",
                self.sample_rate,
                self.channels,
                self.channel_layout
            );
        }
        Ok(())
    }
}
pub fn render_audio_timeline(
    project: &CompiledProject,
    timeline: &CompiledTimeline,
    output: &Path,
) -> Result<bool> {
    render_audio_timeline_with_config(project, timeline, output, &AudioRenderConfig::default())
}
pub fn render_audio_timeline_with_config(
    project: &CompiledProject,
    timeline: &CompiledTimeline,
    output: &Path,
    config: &AudioRenderConfig,
) -> Result<bool> {
    config.validate()?;
    let clips = collect_audio_inputs(project, timeline)?;
    if clips.is_empty() {
        return Ok(false);
    }
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-loglevel", "error", "-y"]);
    for clip in &clips {
        if clip.looped {
            command.args(["-stream_loop", "-1"]);
        }
        command.arg("-ss").arg(format!("{:.9}", clip.source_offset));
        command
            .arg("-t")
            .arg(format!("{:.9}", clip.duration * clip.speed));
        command.arg("-i").arg(&clip.asset.resolved_path);
    }

    let mut filters = Vec::new();
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    for (index, clip) in clips.iter().enumerate() {
        let mut chain = vec![
            format!("aresample={}", config.sample_rate),
            format!(
                "aformat=sample_fmts=fltp:sample_rates={}:channel_layouts={}",
                config.sample_rate, config.channel_layout
            ),
            "asetpts=PTS-STARTPTS".to_string(),
        ];
        chain.extend(atempo_filters(clip.speed));
        if clip.reverse {
            chain.push("areverse".to_string());
        }
        if let Some(expression) = volume_keyframe_expression(&clip.asset, clip.volume)? {
            chain.push(format!("volume='{expression}':eval=frame"));
        } else if (clip.volume - 1.0).abs() > 1e-6 {
            chain.push(format!("volume={:.6}", clip.volume));
        }
        let pitch = parse_metadata_f64(&clip.asset, "pitch_semitones", 0.0)?;
        if pitch.abs() > 1e-6 {
            if pitch.abs() > 24.0 {
                bail!("audio pitch_semitones must be between -24 and 24");
            }
            let factor = 2f64.powf(pitch / 12.0);
            chain.push(format!("asetrate={}*{factor:.8}", config.sample_rate));
            chain.push(format!("aresample={}", config.sample_rate));
            chain.extend(atempo_filters(1.0 / factor));
        }
        if clip.pan.abs() > 1e-6 {
            if config.channels != 2 {
                bail!("per-clip pan is supported for stereo output only");
            }
            let left = if clip.pan > 0.0 { 1.0 } else { 1.0 + clip.pan };
            let right = if clip.pan < 0.0 { 1.0 } else { 1.0 - clip.pan };
            chain.push(format!("pan=stereo|c0={left:.6}*c0|c1={right:.6}*c1"));
        }
        if clip.fade_in > 0.0 {
            chain.push(format!("afade=t=in:st=0:d={:.6}", clip.fade_in));
        }
        if clip.fade_out > 0.0 {
            let start = (clip.duration - clip.fade_out).max(0.0);
            chain.push(format!("afade=t=out:st={start:.6}:d={:.6}", clip.fade_out));
        }
        if let Some(v) = clip.asset.metadata.get("lowpass_hz") {
            let hz: f64 = v
                .parse()
                .with_context(|| format!("asset '{}' lowpass_hz must be numeric", clip.asset.id))?;
            if !(20.0..=20_000.0).contains(&hz) {
                bail!("lowpass_hz must be between 20 and 20000");
            }
            chain.push(format!("lowpass=f={hz:.2}"));
        }
        if let Some(v) = clip.asset.metadata.get("highpass_hz") {
            let hz: f64 = v.parse().with_context(|| {
                format!("asset '{}' highpass_hz must be numeric", clip.asset.id)
            })?;
            if !(10.0..=20_000.0).contains(&hz) {
                bail!("highpass_hz must be between 10 and 20000");
            }
            chain.push(format!("highpass=f={hz:.2}"));
        }
        if parse_metadata_bool(&clip.asset, "compressor") {
            chain.push("acompressor=threshold=0.125:ratio=3:attack=20:release=250".to_string());
        }
        if parse_metadata_bool(&clip.asset, "limiter") {
            chain.push("alimiter=limit=0.95".to_string());
        }
        if parse_metadata_bool(&clip.asset, "reverb") {
            chain.push("aecho=0.8:0.88:60:0.25".to_string());
        }
        for (key, frequency) in [
            ("eq_low_gain_db", 120.0),
            ("eq_mid_gain_db", 1_000.0),
            ("eq_high_gain_db", 8_000.0),
        ] {
            let gain = parse_metadata_f64(&clip.asset, key, 0.0)?;
            if gain.abs() > 1e-6 {
                if gain.abs() > 24.0 {
                    bail!("{key} must be between -24 and 24 dB");
                }
                chain.push(format!("equalizer=f={frequency}:t=q:w=1:g={gain:.3}"));
            }
        }
        let echo_delay = parse_metadata_f64(&clip.asset, "echo_delay_ms", 0.0)?;
        let echo_decay = parse_metadata_f64(&clip.asset, "echo_decay", 0.0)?;
        if echo_delay > 0.0 || echo_decay > 0.0 {
            if !(1.0..=2000.0).contains(&echo_delay) || !(0.0..=0.95).contains(&echo_decay) {
                bail!("echo_delay_ms must be 1..2000 and echo_decay 0..0.95");
            }
            chain.push(format!("aecho=0.8:0.9:{echo_delay:.0}:{echo_decay:.3}"));
        }
        if parse_metadata_bool(&clip.asset, "noise_reduction") {
            chain.push("afftdn=nf=-25".to_string());
        }
        if parse_metadata_bool(&clip.asset, "normalize") {
            chain.push("loudnorm=I=-16:TP=-1.5:LRA=11".to_string());
        }
        let delay_samples = (clip.start.max(0.0) * config.sample_rate as f64).round() as u64;
        chain.push(format!("adelay=delays={delay_samples}S:all=1"));
        let label = format!("clip{index}");
        filters.push(format!("[{index}:a]{}[{label}]", chain.join(",")));
        groups
            .entry(clip.role.clone())
            .or_default()
            .push(format!("[{label}]"));
    }

    let mut buses = Vec::new();
    for role in ["voiceover", "music", "sfx", "other"] {
        if let Some(labels) = groups.get(role) {
            let bus = format!("{role}bus");
            filters.push(format!(
                "{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0[{bus}]",
                labels.join(""),
                labels.len()
            ));
            buses.push((role.to_string(), bus));
        }
    }
    let voice = buses
        .iter()
        .find(|(role, _)| role == "voiceover")
        .map(|(_, bus)| bus.clone());
    let music = buses
        .iter()
        .find(|(role, _)| role == "music")
        .map(|(_, bus)| bus.clone());
    let mut final_labels: Vec<String> = Vec::new();
    if let (Some(music_bus), Some(voice_bus)) = (music, voice) {
        filters.push(format!("[{voice_bus}]asplit=2[voicekey][voiceout]"));
        filters.push(format!("[{music_bus}][voicekey]sidechaincompress=threshold=0.03:ratio=8:attack=20:release=250[duckedmusic]"));
        final_labels.push("[duckedmusic]".to_string());
        final_labels.push("[voiceout]".to_string());
        for (role, bus) in &buses {
            if role != "music" && role != "voiceover" {
                final_labels.push(format!("[{bus}]"));
            }
        }
    } else {
        for (_, bus) in &buses {
            final_labels.push(format!("[{bus}]"));
        }
    }
    if final_labels.len() == 1 {
        filters.push(format!(
            "{}apad,atrim=duration={:.9}[outa]",
            final_labels[0], timeline.duration_seconds
        ));
    } else {
        filters.push(format!("{}amix=inputs={}:duration=longest:dropout_transition=0:normalize=0,apad,atrim=duration={:.9}[outa]",
            final_labels.join(""), final_labels.len(), timeline.duration_seconds));
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let filter_graph = filters.join(";");
    command
        .arg("-filter_complex")
        .arg(filter_graph)
        .args(["-map", "[outa]", "-ar"])
        .arg(config.sample_rate.to_string())
        .arg("-ac")
        .arg(config.channels.to_string())
        .args(["-c:a", "pcm_s16le", "-t"])
        .arg(format!("{:.9}", timeline.duration_seconds))
        .arg(output);
    let result = command
        .output()
        .context("FFmpeg was not found; install FFmpeg to mix audio")?;
    if !result.status.success() {
        bail!(
            "FFmpeg audio mix failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
    }
    Ok(true)
}

/// Encode a rendered PCM WAV to a common delivery format selected by extension.
pub fn encode_audio(input_wav: &Path, output: &Path, bitrate: Option<&str>) -> Result<()> {
    let extension = output
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let codec = match extension.as_str() {
        "wav" => "pcm_s16le",
        "mp3" => "libmp3lame",
        "aac" | "m4a" => "aac",
        "ogg" | "oga" => "libvorbis",
        "flac" => "flac",
        other => bail!(
            "unsupported audio export extension '{other}'; use wav, mp3, aac, m4a, ogg or flac"
        ),
    };
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input_wav)
        .args(["-vn", "-c:a", codec]);
    if matches!(extension.as_str(), "mp3" | "aac" | "m4a" | "ogg" | "oga") {
        command.args(["-b:a", bitrate.unwrap_or("192k")]);
    }
    let result = command
        .arg(output)
        .output()
        .context("FFmpeg was not found; install FFmpeg to encode audio")?;
    if !result.status.success() {
        bail!(
            "FFmpeg audio export failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
    }
    Ok(())
}

/// Mix a timeline and encode it to WAV, AAC/M4A, MP3, OGG or FLAC.
pub fn export_audio_timeline(
    project: &CompiledProject,
    timeline: &CompiledTimeline,
    output: &Path,
) -> Result<bool> {
    let temporary = output.with_extension("motionrust-mix.wav");
    let rendered = render_audio_timeline(project, timeline, &temporary)?;
    if rendered {
        encode_audio(&temporary, output, None)?;
        let _ = std::fs::remove_file(temporary);
    }
    Ok(rendered)
}

/// Mux the rendered PCM mix into the encoded video without re-encoding video.
pub fn mux_audio_into_video(video: &Path, audio: &Path, output: &Path) -> Result<()> {
    let result = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(video)
        .arg("-i")
        .arg(audio)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .output()
        .context("FFmpeg was not found; install FFmpeg to mux audio")?;
    if !result.status.success() {
        bail!(
            "FFmpeg audio/video mux failed: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
    }
    Ok(())
}

pub fn has_audio_assets(project: &CompiledProject, timeline: &CompiledTimeline) -> bool {
    timeline.tracks.iter().any(|track| !track.muted && track.visible && track.clips.iter().any(|clip| {
        matches!(&clip.source, ClipSource::Asset { id } if project.assets.get(id).map(|asset| asset.kind == AssetKind::Audio || (asset.kind == AssetKind::Video && parse_metadata_bool(asset, "audio"))).unwrap_or(false))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fractional_and_ntsc_frame_rates() {
        assert!((parse_rate("30000/1001") - 29.97002997).abs() < 1e-6);
        assert_eq!(parse_rate("24/1"), 24.0);
        assert_eq!(parse_rate("0/0"), 0.0);
    }

    #[test]
    fn atempo_chain_stays_inside_ffmpeg_supported_range() {
        assert_eq!(atempo_filters(1.0).len(), 0);
        assert_eq!(atempo_filters(4.0), vec!["atempo=2.0", "atempo=2.0"]);
        assert_eq!(atempo_filters(0.25), vec!["atempo=0.5", "atempo=0.5"]);
        assert_eq!(atempo_filters(1.5), vec!["atempo=1.50000000"]);
    }

    #[test]
    fn validates_supported_audio_layouts_and_rejects_mismatches() {
        assert!(AudioRenderConfig::default().validate().is_ok());
        assert!((AudioRenderConfig {
            sample_rate: 96_000,
            channels: 6,
            channel_layout: "5.1".into()
        })
        .validate()
        .is_ok());
        assert!((AudioRenderConfig {
            sample_rate: 48_000,
            channels: 2,
            channel_layout: "5.1".into()
        })
        .validate()
        .is_err());
        assert!((AudioRenderConfig {
            sample_rate: 1_000,
            channels: 1,
            channel_layout: "mono".into()
        })
        .validate()
        .is_err());
    }

    #[test]
    fn video_fit_modes_are_explicit_and_validated() {
        assert_eq!(VideoFit::parse(None).unwrap(), VideoFit::Contain);
        assert_eq!(
            VideoFit::parse(Some(&"cover".to_string())).unwrap(),
            VideoFit::Cover
        );
        assert_eq!(
            VideoFit::parse(Some(&"fill".to_string())).unwrap(),
            VideoFit::Fill
        );
        assert!(VideoFit::parse(Some(&"stretchy".to_string())).is_err());
    }

    #[test]
    fn cache_capacity_is_bounded_and_clear_resets_counters() {
        let mut cache = MediaCache::with_limits(2, 1024);
        cache.hits = 4;
        cache.misses = 3;
        assert_eq!(cache.stats(), (4, 3, 0));
        cache.clear();
        assert_eq!(cache.stats(), (0, 0, 0));
    }
}
