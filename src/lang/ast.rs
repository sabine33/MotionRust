use serde::Deserialize;
use std::collections::BTreeMap;

use super::units::{
    AnchorPoint, Coord2, Length, OpacityValue, Rotation3, Scale2, Size2, TimeValue,
};

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectAst {
    pub schema: String,
    #[serde(default)]
    pub validation: Option<String>,
    pub project: ProjectMetaAst,
    #[serde(default)]
    pub assets: AssetsAst,
    #[serde(default)]
    pub fonts: Vec<FontFaceAst>,
    #[serde(default)]
    pub components: ComponentsAst,
    #[serde(default)]
    pub compositions: Vec<CompositionRefAst>,
    #[serde(default)]
    pub default_composition: Option<String>,
    #[serde(default)]
    pub timelines: Vec<TimelineAst>,
    #[serde(default)]
    pub default_timeline: Option<String>,
    /// Reusable 2D character rigs and character instances.
    #[serde(default)]
    pub characters: Option<serde_yaml::Value>,
    /// Deterministic procedural physics scene.
    #[serde(default)]
    pub physics: Option<serde_yaml::Value>,
    /// Multi-file projects: other MotionScript YAML files whose assets,
    /// fonts, components, compositions and timelines are merged into this
    /// project at compile time. Paths are relative to this project file.
    #[serde(default)]
    pub includes: Vec<IncludeAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// A single file included into a multi-file project.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct IncludeAst {
    pub path: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectMetaAst {
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    pub settings: SettingsAst,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingsAst {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    #[serde(default)]
    pub timebase: Option<String>,
    pub duration: TimeValue,
    #[serde(default = "default_bg")]
    pub background: String,
    #[serde(default)]
    pub color: ColorConfigAst,
    #[serde(default)]
    pub defaults: DefaultsAst,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_bg() -> String {
    "#10151f".to_string()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ColorConfigAst {
    #[serde(default)]
    pub color_space: Option<String>,
    #[serde(default)]
    pub bit_depth: Option<u8>,
    #[serde(default)]
    pub alpha_mode: Option<String>,
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FontFaceAst {
    pub family: String,
    #[serde(default = "default_font_weight")]
    pub weight: u32,
    #[serde(default = "default_font_style")]
    pub style: String,
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_font_weight() -> u32 {
    400
}

fn default_font_style() -> String {
    "normal".to_string()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DefaultsAst {
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_weight: Option<f32>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub opacity: Option<OpacityValue>,
    #[serde(default)]
    pub anchor: Option<AnchorPoint>,
    #[serde(default)]
    pub pivot: Option<AnchorPoint>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Asset declarations supporting map form or list form, and shorthand string paths.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum AssetsAst {
    Map(BTreeMap<String, AssetEntryAst>),
    List(Vec<AssetItemAst>),
}

impl Default for AssetsAst {
    fn default() -> Self {
        AssetsAst::Map(BTreeMap::new())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum AssetEntryAst {
    Path(String),
    Full(AssetDefAst),
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetDefAst {
    #[serde(rename = "type", default = "default_asset_type")]
    pub kind: String,
    pub src: String,
    #[serde(default)]
    pub preload: bool,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    #[serde(default)]
    pub sequence: Option<SequenceAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetItemAst {
    pub id: String,
    #[serde(rename = "type", default = "default_asset_type")]
    pub kind: String,
    pub src: String,
    #[serde(default)]
    pub preload: bool,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    #[serde(default)]
    pub sequence: Option<SequenceAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_asset_type() -> String {
    "auto".to_string()
}

/// Image sequence descriptor: a `%0Nd` filename pattern with a start index,
/// frame count and fps.
#[derive(Debug, Clone, Deserialize)]
pub struct SequenceAst {
    #[serde(default)]
    pub start: u32,
    pub count: u32,
    pub fps: f64,
}

/// A sprite animation: a list of sheet frame indices, a playback fps, and loop.
#[derive(Debug, Clone, Deserialize)]
pub struct SpriteAst {
    pub frames: Vec<u32>,
    pub fps: f64,
    #[serde(rename = "loop", default = "default_true")]
    pub loop_: bool,
}

fn default_true() -> bool {
    true
}

/// One named state of a sprite state machine.
#[derive(Debug, Clone, Deserialize)]
pub struct SpriteStateAst {
    pub name: String,
    pub frames: Vec<u32>,
    pub fps: f64,
    #[serde(rename = "loop", default = "default_true")]
    pub loop_: bool,
}

/// A timed transition between sprite states: after `after` seconds in `from`,
/// switch to `to`.
#[derive(Debug, Clone, Deserialize)]
pub struct StateTransitionAst {
    pub from: String,
    pub to: String,
    pub after: TimeValue,
}

/// Component declarations supporting map form or list form.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ComponentsAst {
    Map(BTreeMap<String, ComponentDefAst>),
    List(Vec<ComponentItemAst>),
}

impl Default for ComponentsAst {
    fn default() -> Self {
        ComponentsAst::Map(BTreeMap::new())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ComponentParamAst {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub default: Option<serde_yaml::Value>,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ParamSpecAst {
    Typed(ComponentParamAst),
    DefaultValue(serde_yaml::Value),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ComponentDefAst {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, ParamSpecAst>,
    #[serde(default)]
    pub defaults: Option<DefaultsAst>,
    #[serde(default)]
    pub objects: Vec<ObjectAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ComponentItemAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, ParamSpecAst>,
    #[serde(default)]
    pub defaults: Option<DefaultsAst>,
    #[serde(default)]
    pub objects: Vec<ObjectAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum CompositionRefAst {
    External(ExternalCompositionRefAst),
    Inline(Box<InlineCompositionAst>),
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExternalCompositionRefAst {
    pub id: String,
    pub file: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InlineCompositionAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub timebase: Option<String>,
    #[serde(default)]
    pub duration: Option<TimeValue>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub color: Option<ColorConfigAst>,
    #[serde(default)]
    pub defaults: Option<DefaultsAst>,
    #[serde(default)]
    pub effects: Option<serde_yaml::Value>,
    /// Audio-reactivity source for this inline composition.
    #[serde(default)]
    pub audio_react: Option<AudioReactAst>,
    /// Optional 2D camera for this inline composition.
    #[serde(default)]
    pub camera: Option<CameraAst>,
    #[serde(default)]
    pub assets: AssetsAst,
    #[serde(default)]
    pub fonts: Vec<FontFaceAst>,
    #[serde(default)]
    pub components: ComponentsAst,
    #[serde(default)]
    pub layers: Vec<LayerAst>,
    #[serde(default)]
    pub timeline: Option<TimelineAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompositionFileAst {
    #[serde(default)]
    pub schema: Option<String>,
    pub composition: CompositionMetaAst,
    #[serde(default)]
    pub assets: AssetsAst,
    #[serde(default)]
    pub fonts: Vec<FontFaceAst>,
    #[serde(default)]
    pub components: ComponentsAst,
    #[serde(default)]
    pub layers: Vec<LayerAst>,
    #[serde(default)]
    pub timeline: Option<TimelineAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompositionMetaAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub timebase: Option<String>,
    #[serde(default)]
    pub duration: Option<TimeValue>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub color: Option<ColorConfigAst>,
    #[serde(default)]
    pub defaults: Option<DefaultsAst>,
    /// Ordered post-composition effect stack.
    #[serde(default)]
    pub effects: Option<serde_yaml::Value>,
    /// Audio-reactivity source, exposing energy/mouth channels to expressions.
    #[serde(default)]
    pub audio_react: Option<AudioReactAst>,
    /// Optional 2D camera: pan, zoom, rotation and fov with animation tracks.
    #[serde(default)]
    pub camera: Option<CameraAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Composition camera declaration (`compositions[].camera`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CameraAst {
    /// Zoom factor; > 1 magnifies. Default 1.
    #[serde(default)]
    pub zoom: Option<f64>,
    /// Roll in degrees around `target`, or `[rx, ry, rz]` for a 3D camera.
    #[serde(default)]
    pub rotation: Option<Rotation3>,
    /// Field of view in degrees (used by the perspective 3D camera).
    #[serde(default)]
    pub fov: Option<f64>,
    /// `2d` (default) or `perspective` (native 3D camera, Level 11).
    #[serde(default)]
    pub projection: Option<String>,
    /// Near/far clipping planes for the perspective camera (world pixels).
    #[serde(default)]
    pub near: Option<f64>,
    #[serde(default)]
    pub far: Option<f64>,
    /// Position in world space: 2D pan `[x, y]`, or `[x, y, z]` for 3D.
    #[serde(default)]
    pub position: Option<AnimValueAst>,
    /// World-space point the camera looks at / zooms about.
    #[serde(default)]
    pub target: Option<AnimValueAst>,
    /// Alias for `target` (the point kept fixed on screen).
    #[serde(default)]
    pub center: Option<AnimValueAst>,
    /// Animation tracks for `camera.zoom`, `camera.position(.x/.y/.z)`,
    /// `camera.target(.x/.y/.z)`, `camera.rotation(.x/.y/.z)`, `camera.fov`.
    #[serde(default)]
    pub animate: Vec<AnimationAst>,
    /// Procedural sky behind 3D geometry: `stars`, `space`, or `none`.
    #[serde(default)]
    pub sky: Option<String>,
    /// Starfield density multiplier (default 1.0).
    #[serde(default)]
    pub sky_density: Option<f64>,
    #[serde(default)]
    pub sky_seed: Option<f64>,
    /// Nebula haze strength (0..1, default 0.35 for `space`/`stars`).
    #[serde(default)]
    pub sky_nebula: Option<f64>,
    /// Post-processing on the 3D pass: bloom strength, threshold, blur radius,
    /// exposure multiplier and supersampling factor (1 or 2).
    #[serde(default)]
    pub bloom: Option<f64>,
    #[serde(default)]
    pub bloom_threshold: Option<f64>,
    #[serde(default)]
    pub bloom_radius: Option<f64>,
    #[serde(default)]
    pub exposure: Option<f64>,
    #[serde(default)]
    pub ssaa: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Declares an audio file whose derived channels are exposed to expressions.
#[derive(Debug, Clone, Deserialize)]
pub struct AudioReactAst {
    /// Audio source path (project-relative).
    pub src: String,
    #[serde(default = "default_audio_react_fps")]
    pub fps: f64,
    #[serde(default)]
    pub duration: Option<TimeValue>,
    #[serde(default)]
    pub offset: Option<TimeValue>,
    #[serde(default = "one_f32")]
    pub gain: f32,
}
fn default_audio_react_fps() -> f64 {
    30.0
}
fn one_f32() -> f32 {
    1.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct LayerAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub opacity: Option<OpacityValue>,
    #[serde(default, alias = "z_index")]
    pub order: Option<i32>,
    #[serde(default)]
    pub blend_mode: Option<String>,
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub defaults: Option<DefaultsAst>,
    #[serde(default)]
    pub objects: Vec<ObjectAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ObjectAst {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub component: Option<String>,
    #[serde(default)]
    pub props: BTreeMap<String, serde_yaml::Value>,
    #[serde(default)]
    pub position: Option<Coord2>,
    #[serde(default)]
    pub size: Option<Size2>,
    #[serde(default)]
    pub radius: Option<Length>,
    #[serde(default)]
    pub corner_radius: Option<Length>,
    #[serde(default)]
    pub sides: Option<u32>,
    #[serde(default)]
    pub star_points: Option<u32>,
    #[serde(default)]
    pub inner_radius: Option<Length>,
    #[serde(default)]
    pub vertices: Vec<Coord2>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub morph_path: Option<String>,
    #[serde(default)]
    pub morph: Option<f64>,
    #[serde(default)]
    pub closed: Option<bool>,
    #[serde(default)]
    pub fill_rule: Option<String>,
    #[serde(default)]
    pub clip_path: Option<String>,
    #[serde(default)]
    pub modifiers: Vec<ShapeModifierAst>,
    /// Sprite-sheet animation: sheet geometry plus a frame sequence.
    #[serde(default)]
    pub frame_w: Option<f64>,
    #[serde(default)]
    pub frame_h: Option<f64>,
    #[serde(default)]
    pub columns: Option<u32>,
    #[serde(default)]
    pub animation: Option<SpriteAst>,
    #[serde(default)]
    pub sprite_states: Option<Vec<SpriteStateAst>>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub transitions: Option<Vec<StateTransitionAst>>,
    #[serde(default)]
    pub text_path: Option<String>,
    #[serde(default)]
    pub text_path_offset: Option<Length>,
    #[serde(default)]
    pub text_reveal: Option<TextRevealAst>,
    #[serde(default)]
    pub spans: Vec<TextSpanAst>,
    #[serde(default)]
    pub scale: Option<Scale2>,
    /// Scalar angle (Z rotation) or `[rx, ry, rz]` Euler angles in degrees.
    #[serde(default)]
    pub rotation: Option<Rotation3>,
    /// Native 3D mesh geometry + material (for `type: mesh`).
    #[serde(default)]
    pub mesh: Option<MeshAst>,
    /// Light source settings (for `type: light`).
    #[serde(default)]
    pub light: Option<LightAst>,
    #[serde(default)]
    pub opacity: Option<OpacityValue>,
    #[serde(default)]
    pub anchor: Option<AnchorPoint>,
    #[serde(default)]
    pub pivot: Option<AnchorPoint>,
    #[serde(default)]
    pub style: StyleAst,
    #[serde(default)]
    pub defaults: Option<DefaultsAst>,
    #[serde(default)]
    pub children: Vec<ObjectAst>,
    #[serde(default)]
    pub animations: Vec<AnimationAst>,
    /// Ordered per-object effect stack (blur, glow, shadow, …).
    #[serde(default)]
    pub effects: Option<serde_yaml::Value>,
    /// Draw order within the layer (lower draws first).
    #[serde(default)]
    pub layer: i32,
    #[serde(default)]
    pub blend_mode: Option<String>,
    #[serde(default)]
    pub annotations: BTreeMap<String, serde_yaml::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Native 3D mesh geometry (`objects[].mesh` for `type: mesh`).
///
/// Either pick a procedural `primitive` (`sphere`, `box`, `plane`, `torus`,
/// `ring`, `cylinder`, `cone`, `disc`) or provide inline `vertices` + `faces`.
/// Geometry is compiled once into world-unit triangles; material shading is
/// evaluated in the native CPU 3D pass (`src/three_d/`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MeshAst {
    #[serde(default)]
    pub primitive: Option<String>,
    #[serde(default)]
    pub radius: Option<f64>,
    #[serde(default)]
    pub inner_radius: Option<f64>,
    #[serde(default)]
    pub outer_radius: Option<f64>,
    #[serde(default)]
    pub tube_radius: Option<f64>,
    /// Box/plane dimensions `[x, y, z]`.
    #[serde(default)]
    pub size: Option<[f64; 3]>,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
    #[serde(default)]
    pub depth: Option<f64>,
    /// Longitude / around-axis subdivision count.
    #[serde(default)]
    pub segments: Option<u32>,
    /// Latitude / tube subdivision count.
    #[serde(default)]
    pub rings: Option<u32>,
    /// Inline mesh vertices in local 3D coordinates.
    #[serde(default)]
    pub vertices: Vec<[f64; 3]>,
    /// Inline mesh faces (triangles or convex polygons, CCW winding).
    #[serde(default)]
    pub faces: Vec<Vec<usize>>,
    /// Optional per-vertex UV coordinates for inline meshes.
    #[serde(default)]
    pub uvs: Vec<[f64; 2]>,
    /// Face normals stay flat (default true for boxes/inline meshes).
    #[serde(default)]
    pub flat_shading: Option<bool>,
    #[serde(default)]
    pub material: Option<MaterialAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Procedural PBR-lite material for native 3D meshes.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MaterialAst {
    /// Texture preset: solid, noise, bands, earth, gas, rock, moon, mars,
    /// sun, rings.
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub color2: Option<String>,
    #[serde(default)]
    pub color3: Option<String>,
    #[serde(default)]
    pub spot_color: Option<String>,
    #[serde(default)]
    pub spot_lat: Option<f64>,
    #[serde(default)]
    pub spot_lon: Option<f64>,
    #[serde(default)]
    pub spot_radius: Option<f64>,
    /// Procedural noise frequency.
    #[serde(default)]
    pub scale: Option<f64>,
    /// Latitude band frequency for gas giants.
    #[serde(default)]
    pub bands: Option<f64>,
    #[serde(default)]
    pub turbulence: Option<f64>,
    #[serde(default)]
    pub seed: Option<f64>,
    /// Emission colour (linear multiplier) and strength.
    #[serde(default)]
    pub emissive: Option<String>,
    #[serde(default)]
    pub emissive_strength: Option<f64>,
    #[serde(default)]
    pub roughness: Option<f64>,
    #[serde(default)]
    pub specular: Option<f64>,
    #[serde(default)]
    pub opacity: Option<f64>,
    #[serde(default)]
    pub atmosphere: Option<String>,
    #[serde(default)]
    pub atmosphere_strength: Option<f64>,
    #[serde(default)]
    pub double_sided: Option<bool>,
    #[serde(default)]
    pub texture_width: Option<u32>,
    #[serde(default)]
    pub texture_height: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// Light source object (`objects[].light` for `type: light`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LightAst {
    /// `point` (default), `directional`, or `ambient`.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub intensity: Option<f64>,
    /// Point-light falloff distance; 0 disables distance attenuation.
    #[serde(default)]
    pub range: Option<f64>,
    /// Direction light travels for `directional` lights (default from position
    /// toward the origin).
    #[serde(default)]
    pub direction: Option<[f64; 3]>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShapeModifierAst {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
    #[serde(default)]
    pub offset: Option<f64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TextRevealAst {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub start: TimeValue,
    #[serde(default)]
    pub duration: TimeValue,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TextSpanAst {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GradientStopAst {
    pub offset: f64,
    pub color: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GradientAst {
    #[serde(rename = "type", default = "default_gradient_type")]
    pub kind: String,
    #[serde(default)]
    pub from: Option<Coord2>,
    #[serde(default)]
    pub to: Option<Coord2>,
    #[serde(default)]
    pub center: Option<Coord2>,
    #[serde(default)]
    pub radius: Option<Length>,
    #[serde(default)]
    pub stops: Vec<GradientStopAst>,
    #[serde(default)]
    pub spread: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_gradient_type() -> String {
    "linear".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatternAst {
    #[serde(rename = "type", default = "default_pattern_type")]
    pub kind: String,
    #[serde(default)]
    pub cell: Option<f64>,
    #[serde(default)]
    pub period: Option<f64>,
    #[serde(default)]
    pub duty: Option<f64>,
    #[serde(default)]
    pub angle: Option<f64>,
    #[serde(default)]
    pub color_a: Option<String>,
    #[serde(default)]
    pub color_b: Option<String>,
    #[serde(default)]
    pub offset: Option<Coord2>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_pattern_type() -> String {
    "checker".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct StrokeAst {
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub gradient: Option<GradientAst>,
    #[serde(default)]
    pub width: Option<Length>,
    #[serde(default)]
    pub dash: Vec<Length>,
    #[serde(default)]
    pub dash_offset: Option<Length>,
    #[serde(default)]
    pub cap: Option<String>,
    #[serde(default)]
    pub join: Option<String>,
    #[serde(default)]
    pub miter_limit: Option<f64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StyleAst {
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub gradient: Option<GradientAst>,
    #[serde(default)]
    pub pattern: Option<PatternAst>,
    #[serde(default)]
    pub stroke: Option<String>,
    #[serde(default)]
    pub stroke_width: Option<Length>,
    #[serde(default)]
    pub strokes: Vec<StrokeAst>,
    #[serde(default)]
    pub dash: Vec<Length>,
    #[serde(default)]
    pub dash_offset: Option<Length>,
    #[serde(default)]
    pub cap: Option<String>,
    #[serde(default)]
    pub join: Option<String>,
    #[serde(default)]
    pub miter_limit: Option<f64>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_weight: Option<f32>,
    #[serde(default)]
    pub font_fallbacks: Vec<String>,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub letter_spacing: Option<f64>,
    #[serde(default)]
    pub line_height: Option<f64>,
    #[serde(default)]
    pub wrap: Option<bool>,
    #[serde(default)]
    pub max_width: Option<Length>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum AnimValueAst {
    Scalar(f64),
    Vec2([f64; 2]),
    Vec3([f64; 3]),
    ColorOrStr(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct KeyframeAst {
    pub time: TimeValue,
    pub value: AnimValueAst,
    #[serde(default = "default_easing")]
    pub easing: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnimationAst {
    #[serde(default)]
    pub property: String,
    #[serde(default)]
    pub from: Option<AnimValueAst>,
    #[serde(default)]
    pub to: Option<AnimValueAst>,
    #[serde(default)]
    pub keyframes: Vec<KeyframeAst>,
    #[serde(default)]
    pub start: TimeValue,
    #[serde(default)]
    pub delay: Option<TimeValue>,
    #[serde(default)]
    pub duration: TimeValue,
    #[serde(default = "default_easing")]
    pub easing: String,
    #[serde(default)]
    pub repeat: Option<serde_yaml::Value>,
    #[serde(default)]
    pub yoyo: bool,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub composition: Option<String>,
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub amount: Option<f64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for TimeValue {
    fn default() -> Self {
        TimeValue::Seconds(0.0)
    }
}

fn default_easing() -> String {
    "linear".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimelineAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub timebase: Option<String>,
    #[serde(default)]
    pub duration: Option<TimeValue>,
    #[serde(default)]
    pub range: Option<TimeRangeAst>,
    #[serde(default)]
    pub work_area: Option<TimeRangeAst>,
    #[serde(default, alias = "loop")]
    pub loop_mode: Option<String>,
    #[serde(default)]
    pub reverse: Option<bool>,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub tracks: Vec<TrackAst>,
    #[serde(default)]
    pub markers: Vec<MarkerAst>,
    #[serde(default)]
    pub events: Vec<TimelineEventAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimeRangeAst {
    #[serde(default)]
    pub start: TimeValue,
    pub end: TimeValue,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrackAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "z_index")]
    pub order: Option<i32>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub muted: Option<bool>,
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub opacity: Option<OpacityValue>,
    #[serde(default)]
    pub blend_mode: Option<String>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub clips: Vec<ClipAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClipAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub composition: Option<String>,
    #[serde(default)]
    pub timeline: Option<String>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub start: TimeValue,
    #[serde(default)]
    pub end: Option<TimeValue>,
    #[serde(default)]
    pub duration: Option<TimeValue>,
    #[serde(default)]
    pub offset: Option<TimeValue>,
    #[serde(default)]
    pub in_point: Option<TimeValue>,
    #[serde(default)]
    pub out_point: Option<TimeValue>,
    #[serde(default)]
    pub trim_start: Option<TimeValue>,
    #[serde(default)]
    pub trim_end: Option<TimeValue>,
    #[serde(default, alias = "z_index")]
    pub order: Option<i32>,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub opacity: Option<OpacityValue>,
    #[serde(default)]
    pub blend_mode: Option<String>,
    #[serde(default, alias = "time_scale")]
    pub speed: Option<f64>,
    #[serde(default)]
    pub reverse: Option<bool>,
    #[serde(default, alias = "loop")]
    pub loop_mode: Option<String>,
    #[serde(default)]
    pub loop_count: Option<u32>,
    #[serde(default)]
    pub freeze_frame: Option<TimeValue>,
    #[serde(default)]
    pub freeze_ranges: Vec<FreezeRangeAst>,
    #[serde(default)]
    pub time_remap: Vec<TimeRemapKeyframeAst>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FreezeRangeAst {
    pub at: TimeValue,
    pub duration: TimeValue,
    #[serde(default)]
    pub source_time: Option<TimeValue>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimeRemapKeyframeAst {
    pub at: TimeValue,
    pub source_time: TimeValue,
    #[serde(default = "default_easing")]
    pub easing: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarkerAst {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    pub time: TimeValue,
    #[serde(default)]
    pub duration: Option<TimeValue>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TimelineEventAst {
    pub id: String,
    pub name: String,
    pub time: TimeValue,
    #[serde(default)]
    pub payload: BTreeMap<String, serde_yaml::Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}
