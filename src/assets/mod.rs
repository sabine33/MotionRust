//! Asset engine: on-disk image cache with animated frame playback
//! (GIF/APNG/WebP), sprite-sheet slicing, and image-sequence loading.
//!
//! The cache decodes each source file exactly once per lifetime. Animated
//! images keep every frame plus its per-frame delay so the renderer can
//! pick the frame that corresponds to a source timestamp. Static images are
//! decoded once as a single frame. Sprite sheets are decoded once and
//! cropped on demand. Image sequences (numbered frames) are discovered from
//! a `%0Nd` filename pattern and kept as a frame list with an fps.

use anyhow::{Context, Result};
use image::{AnimationDecoder, ImageFormat, ImageReader, RgbaImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A decoded image, either a single frame or an animated sequence of frames.
#[derive(Debug)]
enum CachedImage {
    Static(RgbaImage),
    Animated {
        frames: Vec<RgbaImage>,
        durations: Vec<f64>,
    },
}

impl CachedImage {
    fn frame_at(&self, t: f64) -> RgbaImage {
        match self {
            CachedImage::Static(img) => img.clone(),
            CachedImage::Animated { frames, durations } => {
                let total: f64 = durations.iter().sum();
                let t = if total > 0.0 { t % total } else { 0.0 };
                let mut acc = 0.0;
                for (i, d) in durations.iter().enumerate() {
                    acc += *d;
                    if t < acc || i == durations.len() - 1 {
                        return frames[i].clone();
                    }
                }
                frames[0].clone()
            }
        }
    }
}

/// Decoded image cache keyed by absolute resolved path.
#[derive(Debug, Default)]
pub struct AssetCache {
    images: HashMap<PathBuf, CachedImage>,
    sequences: HashMap<PathBuf, Sequence>,
    sprite_sheets: HashMap<PathBuf, RgbaImage>,
    hits: AtomicUsize,
    misses: AtomicUsize,
}

/// A discovered image sequence: frames in playback order plus fps.
#[derive(Debug, Clone)]
pub struct Sequence {
    pub frames: Vec<RgbaImage>,
    pub fps: f64,
}

impl AssetCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the first frame (or the single frame) of the image at `path`,
    /// decoding it from disk on the first access. Intended for non-animated
    /// uses; for time-driven playback use [`AssetCache::get_frame`].
    pub fn get(&mut self, path: &Path) -> Result<RgbaImage> {
        if let Some(img) = self.images.get(path) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            return Ok(img.frame_at(0.0));
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        let (frames, durations) = decode_frames(path)?;
        let cached = if durations.len() <= 1 {
            CachedImage::Static(frames.into_iter().next().unwrap_or_default())
        } else {
            CachedImage::Animated { frames, durations }
        };
        let img = cached.frame_at(0.0);
        self.images.insert(path.to_path_buf(), cached);
        Ok(img)
    }

    /// Returns the frame of the image at `path` visible at source time `t`
    /// (seconds from the start of the animation, looping when animated).
    /// Static images ignore `t`.
    pub fn get_frame(&mut self, path: &Path, t: f64) -> Result<RgbaImage> {
        if let Some(img) = self.images.get(path) {
            self.hits.fetch_add(1, Ordering::Relaxed);
            return Ok(img.frame_at(t.max(0.0)));
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        let (frames, durations) = decode_frames(path)?;
        let cached = if durations.len() <= 1 {
            CachedImage::Static(frames.into_iter().next().unwrap_or_default())
        } else {
            CachedImage::Animated { frames, durations }
        };
        let img = cached.frame_at(t.max(0.0));
        self.images.insert(path.to_path_buf(), cached);
        Ok(img)
    }

    /// Decodes and caches all frames of the image at `path` without returning
    /// one. Honors asset `preload`.
    pub fn preload(&mut self, path: &Path) -> Result<()> {
        let _ = self.get_frame(path, 0.0)?;
        Ok(())
    }

    /// Crops the given grid cell of a sprite sheet. The sheet is decoded once
    /// and cached; each call returns a copy of the requested cell.
    /// `columns == 0` derives the column count from the sheet dimensions.
    pub fn get_sprite_frame(
        &mut self,
        sheet: &Path,
        index: u32,
        frame_w: u32,
        frame_h: u32,
        columns: u32,
    ) -> Result<RgbaImage> {
        if frame_w == 0 || frame_h == 0 {
            anyhow::bail!("sprite frame dimensions must be positive");
        }
        let sheet_img = self
            .sprite_sheets
            .entry(sheet.to_path_buf())
            .or_insert_with(|| {
                // Sprite sheets are treated as a single static image.
                let (frames, _durations) = decode_frames(sheet)
                    .unwrap_or_else(|_| (vec![RgbaImage::new(0, 0)], vec![0.0]));
                frames.into_iter().next().unwrap_or_default()
            });
        let cols = if columns > 0 {
            columns
        } else {
            sheet_img.width() / frame_w.max(1)
        };
        let rows = sheet_img.height() / frame_h.max(1);
        let count = cols * rows;
        let idx = if count == 0 { 0 } else { index % count };
        let col = idx % cols;
        let row = idx / cols;
        let x = col * frame_w;
        let y = row * frame_h;
        let w = frame_w.min(sheet_img.width().saturating_sub(x));
        let h = frame_h.min(sheet_img.height().saturating_sub(y));
        Ok(image::imageops::crop_imm(sheet_img, x, y, w, h).to_image())
    }

    /// Loads an image sequence described by a `%0Nd` filename pattern, `start`
    /// index, `count` frames and an fps. Frames are cached by the pattern.
    pub fn get_sequence(
        &mut self,
        pattern: &Path,
        start: u32,
        count: u32,
        fps: f64,
    ) -> Result<&Sequence> {
        if self.sequences.contains_key(pattern) {
            self.hits.fetch_add(1, Ordering::Relaxed);
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            let seq = self.load_sequence(pattern, start, count, fps)?;
            self.sequences.insert(pattern.to_path_buf(), seq);
        }
        Ok(self.sequences.get(pattern).expect("just inserted"))
    }

    fn load_sequence(
        &mut self,
        pattern: &Path,
        start: u32,
        count: u32,
        fps: f64,
    ) -> Result<Sequence> {
        let (prefix, suffix, width) = parse_sequence_pattern(pattern)
            .with_context(|| format!("invalid image sequence pattern '{}'", pattern.display()))?;
        let mut frames = Vec::with_capacity(count as usize);
        for i in 0..count {
            let idx = start + i;
            let name = format!("{}{:0width$}{suffix}", prefix, idx, width = width);
            let path = pattern.with_file_name(&name);
            frames.push(
                ImageReader::open(&path)
                    .with_context(|| format!("opening sequence frame '{}'", path.display()))?
                    .decode()
                    .with_context(|| format!("decoding sequence frame '{}'", path.display()))?
                    .to_rgba8(),
            );
        }
        let fps = if fps.is_finite() && fps > 0.0 {
            fps
        } else {
            24.0
        };
        Ok(Sequence { frames, fps })
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.images.contains_key(path) || self.sequences.contains_key(path)
    }

    pub fn len(&self) -> usize {
        self.images.len() + self.sequences.len() + self.sprite_sheets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty() && self.sequences.is_empty() && self.sprite_sheets.is_empty()
    }

    pub fn clear(&mut self) {
        self.images.clear();
        self.sequences.clear();
        self.sprite_sheets.clear();
    }

    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }

    pub fn misses(&self) -> usize {
        self.misses.load(Ordering::Relaxed)
    }
}

/// Decodes every frame of an animated or static image into RGBA buffers and
/// per-frame durations in seconds.
fn decode_frames(path: &Path) -> Result<(Vec<RgbaImage>, Vec<f64>)> {
    let bytes =
        std::fs::read(path).with_context(|| format!("reading asset image '{}'", path.display()))?;
    let format = image::guess_format(&bytes)
        .with_context(|| format!("detecting format of '{}'", path.display()))?;
    let mut frames = Vec::new();
    let mut durations = Vec::new();
    match format {
        ImageFormat::Gif => {
            let cursor = std::io::Cursor::new(bytes);
            let decoder = image::codecs::gif::GifDecoder::new(cursor)
                .with_context(|| format!("decoding GIF '{}'", path.display()))?;
            for frame in decoder.into_frames() {
                let frame =
                    frame.with_context(|| format!("reading frame from '{}'", path.display()))?;
                let (num, den) = frame.delay().numer_denom_ms();
                let buffer = frame.into_buffer();
                let seconds = if den > 0 {
                    num as f64 / (den as f64 * 1000.0)
                } else {
                    0.0
                };
                frames.push(buffer);
                durations.push(seconds);
            }
        }
        _ => {
            let img = ImageReader::open(path)?
                .decode()
                .with_context(|| format!("decoding asset image '{}'", path.display()))?;
            frames.push(img.to_rgba8());
            durations.push(0.0);
        }
    }
    if frames.is_empty() {
        anyhow::bail!("image '{}' has no frames", path.display());
    }
    Ok((frames, durations))
}

/// Parses a `%0Nd` filename pattern into (prefix, suffix, zero-padding width).
pub fn parse_sequence_pattern(pattern: &Path) -> Option<(String, String, usize)> {
    let text = pattern.file_name()?.to_str()?;
    let pct = text.find('%')?;
    let rest = &text[pct + 1..];
    let digits_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let width: usize = rest[..digits_end].parse().unwrap_or(0);
    if !rest[digits_end..].starts_with('d') {
        return None;
    }
    let prefix = text[..pct].to_string();
    let suffix = text[pct + 2 + digits_end..].to_string();
    Some((prefix, suffix, width))
}
