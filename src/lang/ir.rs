use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::units::RgbaColor;
use crate::animation::AnimationTrack;
use crate::graphics::RevealMode;
use crate::graphics::{FillRule, Paint, Path, StrokePaint, TextAlign};
use crate::timeline::{CompiledTimeline, Timebase};

#[derive(Debug, Clone)]
pub struct CompiledProject {
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub tags: Vec<String>,
    pub metadata: BTreeMap<String, String>,
    pub settings: CompiledSettings,
    pub assets: BTreeMap<String, CompiledAsset>,
    pub fonts: Vec<CompiledFontFace>,
    pub compositions: Vec<CompiledComposition>,
    pub default_composition: String,
    pub timelines: Vec<CompiledTimeline>,
    pub default_timeline: Option<String>,
    /// Resolved project variables (declared defaults merged with CLI/batch
    /// overrides). Already substituted into `${name}` placeholders at compile
    /// time; kept here for introspection, batch output naming and tooling.
    pub variables: BTreeMap<String, String>,
}

impl CompiledProject {
    pub fn composition(&self, id: Option<&str>) -> Option<&CompiledComposition> {
        let target = id.unwrap_or(&self.default_composition);
        self.compositions.iter().find(|c| c.id == target)
    }

    pub fn timeline(&self, id: Option<&str>) -> Option<&CompiledTimeline> {
        let target = match id {
            Some(name) => name,
            None => self.default_timeline.as_deref()?,
        };
        self.timelines.iter().find(|t| t.id == target)
    }
}

#[derive(Debug, Clone)]
pub struct CompiledSettings {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub timebase: Timebase,
    pub duration_seconds: f64,
    pub background: RgbaColor,
    pub color: CompiledColorConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorSpace {
    #[default]
    Srgb,
    LinearSrgb,
    DisplayP3,
}

impl ColorSpace {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "srgb" => Ok(ColorSpace::Srgb),
            "linear_srgb" | "linear-srgb" | "linear" => Ok(ColorSpace::LinearSrgb),
            "display_p3" | "display-p3" | "p3" => Ok(ColorSpace::DisplayP3),
            other => Err(format!(
                "unsupported color_space '{other}'; expected srgb, linear_srgb, or display_p3"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlphaMode {
    #[default]
    Straight,
    Premultiplied,
}

impl AlphaMode {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "straight" => Ok(AlphaMode::Straight),
            "premultiplied" => Ok(AlphaMode::Premultiplied),
            other => Err(format!(
                "unsupported alpha_mode '{other}'; expected straight or premultiplied"
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompiledColorConfig {
    pub color_space: ColorSpace,
    pub bit_depth: u8,
    pub alpha_mode: AlphaMode,
    pub palette: BTreeMap<String, RgbaColor>,
}

impl Default for CompiledColorConfig {
    fn default() -> Self {
        Self {
            color_space: ColorSpace::Srgb,
            bit_depth: 8,
            alpha_mode: AlphaMode::Straight,
            palette: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Image,
    Font,
    Video,
    Audio,
    Data,
}

impl AssetKind {
    pub fn parse(kind: &str, src: &str) -> Result<Self, String> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "image" | "img" => Ok(AssetKind::Image),
            "image_sequence" | "sequence" => Ok(AssetKind::Image),
            "font" => Ok(AssetKind::Font),
            "video" => Ok(AssetKind::Video),
            "audio" => Ok(AssetKind::Audio),
            "data" | "json" | "yaml" => Ok(AssetKind::Data),
            "auto" => {
                let lower = src.to_ascii_lowercase();
                if lower.ends_with(".png")
                    || lower.ends_with(".jpg")
                    || lower.ends_with(".jpeg")
                    || lower.ends_with(".webp")
                    || lower.ends_with(".gif")
                {
                    Ok(AssetKind::Image)
                } else if lower.ends_with(".ttf")
                    || lower.ends_with(".otf")
                    || lower.ends_with(".woff2")
                {
                    Ok(AssetKind::Font)
                } else if lower.ends_with(".mp4")
                    || lower.ends_with(".mov")
                    || lower.ends_with(".webm")
                {
                    Ok(AssetKind::Video)
                } else if lower.ends_with(".mp3")
                    || lower.ends_with(".wav")
                    || lower.ends_with(".ogg")
                {
                    Ok(AssetKind::Audio)
                } else {
                    Ok(AssetKind::Data)
                }
            }
            other => Err(format!(
                "unsupported asset type '{other}'; expected image, font, video, audio, or data"
            )),
        }
    }
}

impl fmt::Display for AssetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetKind::Image => write!(f, "image"),
            AssetKind::Font => write!(f, "font"),
            AssetKind::Video => write!(f, "video"),
            AssetKind::Audio => write!(f, "audio"),
            AssetKind::Data => write!(f, "data"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompiledAsset {
    pub id: String,
    pub kind: AssetKind,
    pub src: String,
    pub resolved_path: PathBuf,
    pub preload: bool,
    pub metadata: BTreeMap<String, String>,
    /// Image sequence description when the asset is a numbered-frame sequence.
    pub sequence: Option<CompiledSequence>,
}

/// An image sequence backed by a `%0Nd` filename pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledSequence {
    pub pattern: PathBuf,
    pub start: u32,
    pub count: u32,
    pub fps: f64,
}

/// A sprite-sheet animation: either a flat frame sequence or a state machine
/// of named states with timed transitions.
#[derive(Debug, Clone, PartialEq)]
pub enum SpriteAnim {
    Frames {
        frames: Vec<u32>,
        fps: f64,
        looping: bool,
    },
    States {
        states: Vec<CompiledSpriteState>,
        initial: String,
        transitions: Vec<CompiledTransition>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledSpriteState {
    pub name: String,
    pub frames: Vec<u32>,
    pub fps: f64,
    pub looping: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTransition {
    pub from: String,
    pub to: String,
    pub after_seconds: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledSprite {
    pub frame_w: f32,
    pub frame_h: f32,
    /// 0 means derive columns from the sheet dimensions.
    pub columns: u32,
    pub anim: SpriteAnim,
}

/// A font face registered by family/weight/style, resolved to a file.
#[derive(Debug, Clone)]
pub struct CompiledFontFace {
    pub family: String,
    pub weight: u32,
    pub style: String,
    pub path: PathBuf,
}

/// Path trim modifier: keep the length fraction interval
/// `[start + offset, end + offset]` (offset wraps), fractions in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrimSpec {
    pub start: f64,
    pub end: f64,
    pub offset: f64,
}

/// One rich-text span with its resolved color/font.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledTextSpan {
    pub text: String,
    pub color: Option<RgbaColor>,
    pub font_path: Option<PathBuf>,
    pub font_size: Option<f32>,
}

/// Timed text reveal (characters/words/lines).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextRevealSpec {
    pub mode: RevealMode,
    pub start_seconds: f64,
    pub duration_seconds: f64,
}

#[derive(Debug, Clone)]
pub struct CompiledComposition {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub timebase: Timebase,
    pub duration_seconds: f64,
    pub background: RgbaColor,
    pub color: CompiledColorConfig,
    pub layers: Vec<CompiledLayer>,
    /// Ordered composition-level effects, evaluated after all layers.
    pub effects: crate::compositing::EffectChain,
    /// Project-level character rig library attached to this composition.
    pub characters: crate::character::CharacterLibrary,
    /// Project-level procedural physics scene attached to this composition.
    pub physics: crate::physics::PhysicsScene,
    /// Per-composition bounded frame/checkpoint cache for deterministic physics seeking.
    pub physics_cache: Arc<Mutex<crate::physics::SimulationCache>>,
    /// Optional audio analysis that exposes energy/mouth channels to every
    /// expression in this composition (`audio.energy`, `mouth_open`, …).
    pub audio_react: Option<CompiledAudioReact>,
    /// Optional composition camera: pan, zoom (about `target`), rotation and
    /// fov, with the same animation DSL as objects (`camera.zoom`,
    /// `camera.position.x`, `camera.rotation.z`, …).
    pub camera: Option<CompiledCamera>,
    pub timeline: Option<CompiledTimeline>,
}

/// Camera projection mode. `TwoD` keeps the original pan/zoom/roll view
/// transform; `Perspective` activates the native 3D camera (`src/three_d/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraProjection {
    #[default]
    TwoD,
    Perspective,
}

impl CameraProjection {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "2d" | "flat" | "ortho" | "orthographic" => Ok(Self::TwoD),
            "3d" | "perspective" | "persp" => Ok(Self::Perspective),
            other => Err(format!(
                "unsupported camera projection '{other}'; expected 2d or perspective"
            )),
        }
    }
}

/// A compiled composition camera: static base state plus animation tracks
/// evaluated through the universal animation engine.
#[derive(Debug, Clone)]
pub struct CompiledCamera {
    pub base: crate::animation::CameraState,
    pub tracks: Vec<AnimationTrack>,
    /// `Perspective` routes the camera through the 3D renderer; `TwoD` keeps
    /// the legacy 2D post-process view transform.
    pub projection: CameraProjection,
    /// Post/clip settings for the native 3D pass (also used with default
    /// values when a composition contains 3D objects but no 3D camera).
    pub settings3d: crate::three_d::Camera3dSettings,
}

impl CompiledCamera {
    pub fn is_perspective(&self) -> bool {
        self.projection == CameraProjection::Perspective
    }
}

impl CompiledCamera {
    /// Evaluate the camera state at `time` seconds.
    pub fn evaluate(&self, time: f64, fps: f64) -> crate::animation::CameraState {
        if self.tracks.is_empty() {
            return self.base.clone();
        }
        let base_props = crate::animation::EvaluatedProperties {
            camera: self.base.clone(),
            ..Default::default()
        };
        crate::animation::AnimationEngine::evaluate_tracks_with_audio(
            &base_props,
            &self.tracks,
            time,
            fps,
            None,
        )
        .camera
    }

    /// True when the view transform is the identity (no resampling needed).
    pub fn is_identity(state: &crate::animation::CameraState) -> bool {
        (state.zoom - 1.0).abs() < 1e-6
            && state.position[0].abs() < 1e-6
            && state.position[1].abs() < 1e-6
            && state.rotation_deg[2].abs() < 1e-6
    }
}

/// Compiled audio-reactivity setting: which file to analyse, and how.
#[derive(Debug, Clone)]
pub struct CompiledAudioReact {
    /// Absolute path to the decoded audio.
    pub path: PathBuf,
    /// Frame rate for the derived track.
    pub fps: f64,
    /// Duration to analyse.
    pub duration_seconds: f64,
    /// Offset applied when sampling.
    pub offset_seconds: f64,
    /// Channel gain.
    pub gain: f32,
    /// Cached derived track.
    pub track: Arc<Mutex<Option<crate::lipsync::LipSyncTrack>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    Add,
    Subtract,
    Difference,
    Exclusion,
    HardLight,
    SoftLight,
    ColorDodge,
    ColorBurn,
}

impl BlendMode {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "normal" => Ok(BlendMode::Normal),
            "multiply" => Ok(BlendMode::Multiply),
            "screen" => Ok(BlendMode::Screen),
            "overlay" => Ok(BlendMode::Overlay),
            "darken" => Ok(BlendMode::Darken),
            "lighten" => Ok(BlendMode::Lighten),
            "add" | "plus" | "linear-dodge" | "linear_dodge" => Ok(BlendMode::Add),
            "subtract" => Ok(BlendMode::Subtract),
            "difference" => Ok(BlendMode::Difference),
            "exclusion" => Ok(BlendMode::Exclusion),
            "hard-light" | "hard_light" => Ok(BlendMode::HardLight),
            "soft-light" | "soft_light" => Ok(BlendMode::SoftLight),
            "color-dodge" | "color_dodge" => Ok(BlendMode::ColorDodge),
            "color-burn" | "color_burn" => Ok(BlendMode::ColorBurn),
            other => Err(format!(
                "unsupported blend_mode '{other}'; expected normal, multiply, screen, overlay, \
                 darken, lighten, add, subtract, difference, exclusion, hard-light, soft-light, \
                 color-dodge, or color-burn"
            )),
        }
    }

    /// Map to the compositing module's blend mode.
    pub fn to_compositing(self) -> crate::compositing::BlendMode {
        match self {
            BlendMode::Normal => crate::compositing::BlendMode::Normal,
            BlendMode::Multiply => crate::compositing::BlendMode::Multiply,
            BlendMode::Screen => crate::compositing::BlendMode::Screen,
            BlendMode::Overlay => crate::compositing::BlendMode::Overlay,
            BlendMode::Darken => crate::compositing::BlendMode::Darken,
            BlendMode::Lighten => crate::compositing::BlendMode::Lighten,
            BlendMode::Add => crate::compositing::BlendMode::Add,
            BlendMode::Subtract => crate::compositing::BlendMode::Subtract,
            BlendMode::Difference => crate::compositing::BlendMode::Difference,
            BlendMode::Exclusion => crate::compositing::BlendMode::Exclusion,
            BlendMode::HardLight => crate::compositing::BlendMode::HardLight,
            BlendMode::SoftLight => crate::compositing::BlendMode::SoftLight,
            BlendMode::ColorDodge => crate::compositing::BlendMode::ColorDodge,
            BlendMode::ColorBurn => crate::compositing::BlendMode::ColorBurn,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompiledLayer {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub order: i32,
    pub blend_mode: BlendMode,
    pub locked: bool,
    pub objects: Vec<CompiledObject>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectKind {
    Rect,
    RoundedRect,
    Circle,
    Ellipse,
    Line,
    Polygon,
    Star,
    Text,
    Image,
    Sprite,
    Group,
    Null,
    Path,
    Svg,
    /// Native 3D mesh rendered by `src/three_d/`.
    Mesh,
    /// Light source consumed by the 3D renderer.
    Light,
    Custom(String),
}

impl ObjectKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "rect" | "rectangle" | "shape" => Some(ObjectKind::Rect),
            "rounded-rect" | "rounded_rect" | "roundedrect" => Some(ObjectKind::RoundedRect),
            "circle" => Some(ObjectKind::Circle),
            "ellipse" => Some(ObjectKind::Ellipse),
            "line" => Some(ObjectKind::Line),
            "polygon" => Some(ObjectKind::Polygon),
            "star" => Some(ObjectKind::Star),
            "text" => Some(ObjectKind::Text),
            "image" => Some(ObjectKind::Image),
            "sprite" => Some(ObjectKind::Sprite),
            "group" => Some(ObjectKind::Group),
            "null" | "empty" => Some(ObjectKind::Null),
            "path" => Some(ObjectKind::Path),
            "svg" => Some(ObjectKind::Svg),
            "mesh" | "sphere" | "model" => Some(ObjectKind::Mesh),
            "light" => Some(ObjectKind::Light),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CompiledTransform {
    pub position: [f32; 2],
    pub world_position: [f32; 2],
    /// Depth / Z coordinate for native 3D objects (world pixels).
    pub position_z: f32,
    pub world_position_z: f32,
    pub size: [f32; 2],
    pub radius: Option<f32>,
    pub scale: [f32; 2],
    pub world_scale: [f32; 2],
    pub scale_z: f32,
    pub world_scale_z: f32,
    pub rotation_deg: f32,
    pub world_rotation_deg: f32,
    /// Euler XYZ rotation in degrees for 3D objects (Z mirrors rotation_deg).
    pub rotation_xyz_deg: [f32; 3],
    pub world_rotation_xyz_deg: [f32; 3],
    pub opacity: f32,
    pub effective_opacity: f32,
    pub anchor: [f32; 2],
    pub pivot: [f32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct CompiledStyle {
    pub fill: Option<RgbaColor>,
    pub color: Option<RgbaColor>,
    pub stroke: Option<RgbaColor>,
    pub stroke_width: Option<f32>,
    /// Resolved fill paint (gradient/pattern take precedence over `fill`).
    pub fill_paint: Option<Paint>,
    /// All stroke passes (legacy single stroke becomes one entry).
    pub strokes: Vec<StrokePaint>,
    pub font_size: Option<f32>,
    pub font_path: Option<PathBuf>,
    pub font_fallback_paths: Vec<PathBuf>,
    /// Variable-font `wght` value, when a weight was requested.
    pub font_weight: Option<f32>,
    pub align: TextAlign,
    pub letter_spacing: f32,
    pub line_height: f32,
    pub wrap: bool,
    pub max_width: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct CompiledAnimation {
    pub property: String,
    pub from: f32,
    pub to: f32,
    pub start_seconds: f64,
    pub duration_seconds: f64,
    pub easing: String,
}

#[derive(Debug, Clone)]
pub struct CompiledObject {
    pub id: String,
    pub kind: ObjectKind,
    pub name: Option<String>,
    pub parent_id: Option<String>,
    pub visible: bool,
    pub effective_visible: bool,
    /// Per-object blend mode (inherits the layer's when unset).
    pub blend_mode: BlendMode,
    /// True when animations should be evaluated against the local position
    /// (children of a group) rather than the world position.
    pub is_child: bool,
    /// False when `size` came from the 160x100 fallback rather than the
    /// document. Text uses this to anchor against its measured glyph bounds.
    pub size_authored: bool,
    pub transform: CompiledTransform,
    pub style: CompiledStyle,
    pub text: Option<String>,
    pub asset_id: Option<String>,
    pub image_path: Option<PathBuf>,
    /// Vector shape geometry in local (object-box) coordinates, when the
    /// object is a parametric/explicit/SVG shape.
    pub shape_path: Option<Path>,
    pub fill_rule: FillRule,
    /// Clip geometry in local coordinates (SVG path data), when set.
    pub clip_path: Option<Path>,
    /// Path trim modifiers applied in order at render time.
    pub trims: Vec<TrimSpec>,
    /// Rich-text spans (empty = single-span object `text`).
    pub spans: Vec<CompiledTextSpan>,
    pub reveal: Option<TextRevealSpec>,
    /// Text-on-path geometry in local coordinates.
    pub text_path: Option<Path>,
    pub text_path_offset: f64,
    /// Sprite-sheet animation, when this object is a sprite.
    pub sprite: Option<CompiledSprite>,
    /// Image sequence, when this object references a sequence asset.
    pub sequence: Option<CompiledSequence>,
    pub animations: Vec<CompiledAnimation>,
    pub animation_tracks: Vec<AnimationTrack>,
    /// Ordered per-object effects, applied to the object's isolated layer.
    pub effects: crate::compositing::EffectChain,
    /// Compiled 3D mesh geometry + material for `type: mesh` objects.
    pub mesh: Option<Arc<crate::three_d::CompiledMesh>>,
    /// Compiled light parameters for `type: light` objects.
    pub light: Option<Arc<crate::three_d::CompiledLight>>,
}
