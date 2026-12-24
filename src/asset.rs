//! Project asset loading, decoding, caching and sprite utilities (Phase 5).
//!
//! The manager is deliberately independent from the YAML compiler: compiled
//! asset paths can be passed directly, while callers may also resolve paths
//! relative to a project file. Remote access is opt-in through an explicit
//! loader implementation; the core never performs network requests itself.

use anyhow::{anyhow, Context, Result};
use image::{
    codecs::gif::GifDecoder,
    imageops::{self, FilterType},
    AnimationDecoder, DynamicImage, ImageFormat, ImageReader, RgbaImage,
};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// Explicit opt-in interface for remote asset retrieval.
pub trait RemoteAssetLoader: Send + Sync {
    fn load(&self, uri: &str) -> Result<Vec<u8>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFit {
    Contain,
    Cover,
    Fill,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteLoop {
    Once,
    Loop,
    PingPong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpriteRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct SpriteSheet {
    pub image: Arc<RgbaImage>,
    pub frames: Vec<SpriteRect>,
}

impl SpriteSheet {
    /// Slice a regular grid. Extra pixels at the right/bottom are ignored.
    pub fn grid(image: Arc<RgbaImage>, columns: u32, rows: u32) -> Result<Self> {
        if columns == 0 || rows == 0 {
            return Err(anyhow!("sprite grid rows and columns must be > 0"));
        }
        let fw = image.width() / columns;
        let fh = image.height() / rows;
        if fw == 0 || fh == 0 {
            return Err(anyhow!("sprite grid is larger than its image"));
        }
        let mut frames = Vec::with_capacity((columns * rows) as usize);
        for y in 0..rows {
            for x in 0..columns {
                frames.push(SpriteRect {
                    x: x * fw,
                    y: y * fh,
                    width: fw,
                    height: fh,
                });
            }
        }
        Ok(Self { image, frames })
    }

    /// Slice using explicit rectangles, validating every rectangle.
    pub fn from_rects(image: Arc<RgbaImage>, frames: Vec<SpriteRect>) -> Result<Self> {
        if frames.is_empty() {
            return Err(anyhow!("sprite sheet must contain at least one frame"));
        }
        for (i, r) in frames.iter().enumerate() {
            if r.width == 0
                || r.height == 0
                || r.x.checked_add(r.width).is_none_or(|v| v > image.width())
                || r.y.checked_add(r.height).is_none_or(|v| v > image.height())
            {
                return Err(anyhow!("sprite frame {i} is outside the source image"));
            }
        }
        Ok(Self { image, frames })
    }

    pub fn frame(&self, index: usize) -> Option<RgbaImage> {
        let r = *self.frames.get(index)?;
        Some(imageops::crop_imm(&*self.image, r.x, r.y, r.width, r.height).to_image())
    }
}

#[derive(Debug, Clone)]
pub struct SpriteAnimation {
    pub fps: f64,
    pub loop_mode: SpriteLoop,
    pub start_seconds: f64,
}

impl SpriteAnimation {
    pub fn frame_index(&self, elapsed_seconds: f64, frame_count: usize) -> Result<usize> {
        if frame_count == 0 {
            return Err(anyhow!("sprite animation has no frames"));
        }
        if !self.fps.is_finite() || self.fps <= 0.0 {
            return Err(anyhow!("sprite animation fps must be positive"));
        }
        let elapsed = (elapsed_seconds - self.start_seconds).max(0.0);
        let raw = (elapsed * self.fps).floor() as usize;
        if frame_count == 1 {
            return Ok(0);
        }
        Ok(match self.loop_mode {
            SpriteLoop::Once => raw.min(frame_count - 1),
            SpriteLoop::Loop => raw % frame_count,
            SpriteLoop::PingPong => {
                let period = frame_count * 2 - 2;
                let p = raw % period;
                if p < frame_count {
                    p
                } else {
                    period - p
                }
            }
        })
    }
}

#[derive(Debug, Clone)]
struct CacheEntry {
    image: Arc<RgbaImage>,
    bytes: usize,
    modified: Option<SystemTime>,
    file_len: u64,
}

/// Bounded decoded-image cache with metadata-based invalidation and LRU eviction.
pub struct AssetManager {
    root: PathBuf,
    budget_bytes: usize,
    used_bytes: usize,
    cache: HashMap<PathBuf, CacheEntry>,
    lru: VecDeque<PathBuf>,
    remote: Option<Arc<dyn RemoteAssetLoader>>,
}

impl AssetManager {
    pub fn new(project_file: impl AsRef<Path>, budget_bytes: usize) -> Result<Self> {
        let project = project_file.as_ref();
        let root = project
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()
            .with_context(|| format!("resolving project directory for {}", project.display()))?;
        Ok(Self {
            root,
            budget_bytes: budget_bytes.max(4),
            used_bytes: 0,
            cache: HashMap::new(),
            lru: VecDeque::new(),
            remote: None,
        })
    }

    pub fn with_remote_loader(mut self, loader: Arc<dyn RemoteAssetLoader>) -> Self {
        self.remote = Some(loader);
        self
    }

    pub fn resolve(&self, src: impl AsRef<str>) -> Result<PathBuf> {
        let src = src.as_ref();
        if src.contains("://") {
            return Err(anyhow!(
                "remote asset requires load_remote and explicit remote loader"
            ));
        }
        let path = Path::new(src);
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        };
        let canonical = joined
            .canonicalize()
            .with_context(|| format!("asset not found: {}", joined.display()))?;
        if !canonical.starts_with(&self.root) {
            return Err(anyhow!("asset path escapes the project directory: {}", src));
        }
        if !canonical.is_file() {
            return Err(anyhow!("asset is not a file: {}", canonical.display()));
        }
        Ok(canonical)
    }

    pub fn load(&mut self, src: impl AsRef<str>) -> Result<Arc<RgbaImage>> {
        let path = self.resolve(src)?;
        let metadata = fs::metadata(&path)?;
        let modified = metadata.modified().ok();
        if let Some(entry) = self.cache.get(&path) {
            if entry.modified == modified && entry.file_len == metadata.len() {
                let image = Arc::clone(&entry.image);
                self.touch(&path);
                return Ok(image);
            }
        }
        self.remove_cached(&path);
        let decoded = ImageReader::open(&path)?
            .with_guessed_format()?
            .decode()
            .with_context(|| format!("decoding image {}", path.display()))?
            .to_rgba8();
        self.insert(path, decoded, modified, metadata.len())
    }

    pub fn load_remote(&self, uri: &str) -> Result<RgbaImage> {
        let loader = self.remote.as_ref().ok_or_else(|| {
            anyhow!("remote loading is disabled; configure a RemoteAssetLoader explicitly")
        })?;
        let bytes = loader.load(uri)?;
        image::load_from_memory(&bytes)
            .context("decoding remote image")
            .map(DynamicImage::into_rgba8)
    }

    fn insert(
        &mut self,
        path: PathBuf,
        image: RgbaImage,
        modified: Option<SystemTime>,
        file_len: u64,
    ) -> Result<Arc<RgbaImage>> {
        let bytes = image.as_raw().len();
        if bytes > self.budget_bytes {
            return Err(anyhow!(
                "decoded image needs {bytes} bytes, exceeding cache budget {} bytes",
                self.budget_bytes
            ));
        }
        while self.used_bytes + bytes > self.budget_bytes {
            let Some(old) = self.lru.pop_front() else {
                break;
            };
            if let Some(entry) = self.cache.remove(&old) {
                self.used_bytes = self.used_bytes.saturating_sub(entry.bytes);
            }
        }
        let image = Arc::new(image);
        self.cache.insert(
            path.clone(),
            CacheEntry {
                image: Arc::clone(&image),
                bytes,
                modified,
                file_len,
            },
        );
        self.used_bytes += bytes;
        self.touch(&path);
        Ok(image)
    }

    fn touch(&mut self, path: &Path) {
        self.lru.retain(|p| p != path);
        self.lru.push_back(path.to_path_buf());
    }

    fn remove_cached(&mut self, path: &Path) {
        if let Some(entry) = self.cache.remove(path) {
            self.used_bytes = self.used_bytes.saturating_sub(entry.bytes);
        }
        self.lru.retain(|p| p != path);
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.lru.clear();
        self.used_bytes = 0;
    }
    pub fn cached_bytes(&self) -> usize {
        self.used_bytes
    }
    pub fn cache_entries(&self) -> usize {
        self.cache.len()
    }

    pub fn preload<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) -> Result<()> {
        for path in paths {
            self.load(path)?;
        }
        Ok(())
    }

    pub fn thumbnail(&mut self, src: &str, max_width: u32, max_height: u32) -> Result<RgbaImage> {
        if max_width == 0 || max_height == 0 {
            return Err(anyhow!("thumbnail dimensions must be > 0"));
        }
        let image = self.load(src)?;
        Ok(imageops::thumbnail(&*image, max_width, max_height))
    }

    /// Fit an image into a target rectangle. Cover crops centrally; contain preserves all pixels.
    pub fn fit(image: &RgbaImage, width: u32, height: u32, mode: ImageFit) -> Result<RgbaImage> {
        if width == 0 || height == 0 {
            return Err(anyhow!("target dimensions must be > 0"));
        }
        Ok(match mode {
            ImageFit::Fill => imageops::resize(image, width, height, FilterType::Lanczos3),
            ImageFit::None => image.clone(),
            ImageFit::Contain => {
                let (sw, sh) = (image.width() as f64, image.height() as f64);
                let scale = (width as f64 / sw).min(height as f64 / sh);
                let rw = (sw * scale).round().max(1.0) as u32;
                let rh = (sh * scale).round().max(1.0) as u32;
                let resized = imageops::resize(image, rw, rh, FilterType::Lanczos3);
                let mut canvas = RgbaImage::new(width, height);
                imageops::overlay(
                    &mut canvas,
                    &resized,
                    ((width - rw) / 2) as i64,
                    ((height - rh) / 2) as i64,
                );
                canvas
            }
            ImageFit::Cover => {
                let (sw, sh) = (image.width() as f64, image.height() as f64);
                let scale = (width as f64 / sw).max(height as f64 / sh);
                let rw = (sw * scale).ceil() as u32;
                let rh = (sh * scale).ceil() as u32;
                let resized = imageops::resize(image, rw, rh, FilterType::Lanczos3);
                imageops::crop_imm(&resized, (rw - width) / 2, (rh - height) / 2, width, height)
                    .to_image()
            }
        })
    }

    /// Decode all GIF frames, composited by the image decoder.
    pub fn load_gif_frames(path: impl AsRef<Path>) -> Result<Vec<(RgbaImage, u32)>> {
        let file = fs::File::open(path.as_ref())?;
        let decoder = GifDecoder::new(BufReader::new(file))?;
        decoder
            .into_frames()
            .collect_frames()
            .context("decoding GIF frames")
            .map(|frames| {
                frames
                    .into_iter()
                    .map(|f| {
                        let (n, d) = f.delay().numer_denom_ms();
                        (f.into_buffer(), n.checked_div(d).unwrap_or(0))
                    })
                    .collect()
            })
    }

    /// Decode an arbitrary supported image from memory (PNG/JPEG/WebP/GIF).
    pub fn decode(bytes: &[u8]) -> Result<RgbaImage> {
        image::load_from_memory(bytes)
            .context("decoding image bytes")
            .map(DynamicImage::into_rgba8)
    }

    pub fn format(path: impl AsRef<Path>) -> Result<ImageFormat> {
        ImageReader::open(path)?
            .with_guessed_format()?
            .format()
            .ok_or_else(|| anyhow!("unknown image format"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_grid_and_playback_modes() {
        let image = Arc::new(RgbaImage::new(40, 20));
        let sheet = SpriteSheet::grid(image, 4, 2).unwrap();
        assert_eq!(sheet.frames.len(), 8);
        assert_eq!(
            sheet.frames[7],
            SpriteRect {
                x: 30,
                y: 10,
                width: 10,
                height: 10
            }
        );
        let once = SpriteAnimation {
            fps: 2.0,
            loop_mode: SpriteLoop::Once,
            start_seconds: 0.0,
        };
        let ping = SpriteAnimation {
            loop_mode: SpriteLoop::PingPong,
            ..once.clone()
        };
        assert_eq!(once.frame_index(50.0, 4).unwrap(), 3);
        assert_eq!(ping.frame_index(2.0, 4).unwrap(), 2);
        assert_eq!(ping.frame_index(3.0, 4).unwrap(), 0);
    }

    #[test]
    fn invalid_sprite_rect_is_rejected() {
        let image = Arc::new(RgbaImage::new(8, 8));
        assert!(SpriteSheet::from_rects(
            image,
            vec![SpriteRect {
                x: 7,
                y: 7,
                width: 2,
                height: 2
            }]
        )
        .is_err());
    }

    #[test]
    fn fit_cover_has_exact_dimensions() {
        let image = RgbaImage::new(20, 10);
        let out = AssetManager::fit(&image, 8, 8, ImageFit::Cover).unwrap();
        assert_eq!((out.width(), out.height()), (8, 8));
    }
}
