//! CPU compositing primitives for MotionRust.
//!
//! All images use straight-alpha RGBA8 at module boundaries. Blend equations are
//! evaluated in normalized floating point and converted once per destination pixel.
//! The graph is immutable during evaluation and caches node outputs by frame key.
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::{bail, Result};
use image::{Rgba, RgbaImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskMode {
    Alpha,
    Luminance,
    InvertedAlpha,
    InvertedLuminance,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositeParams {
    pub opacity: f32,
    pub blend: BlendMode,
}
impl Default for CompositeParams {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            blend: BlendMode::Normal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    GaussianBlur {
        radius: f32,
    },
    MotionBlur {
        angle_degrees: f32,
        distance: f32,
        samples: u8,
    },
    DropShadow {
        dx: f32,
        dy: f32,
        blur: f32,
        color: [u8; 4],
        opacity: f32,
    },
    InnerShadow {
        dx: f32,
        dy: f32,
        blur: f32,
        color: [u8; 4],
        opacity: f32,
    },
    Glow {
        radius: f32,
        color: [u8; 4],
        intensity: f32,
    },
    HueSaturation {
        hue_degrees: f32,
        saturation: f32,
        brightness: f32,
    },
    Exposure {
        stops: f32,
    },
    Contrast {
        amount: f32,
        pivot: f32,
    },
    Vignette {
        amount: f32,
        radius: f32,
        softness: f32,
    },
    Grain {
        amount: f32,
        seed: u64,
    },
    Pixelate {
        block_size: u32,
    },
    WaveDistortion {
        amplitude: f32,
        wavelength: f32,
        phase: f32,
        horizontal: bool,
    },
    ChromaticAberration {
        amount: f32,
        angle_degrees: f32,
    },
    /// Deterministic procedural displacement field (seeded per pixel).
    DisplacementMap {
        amount: f32,
        seed: u64,
    },
    /// Directional rim light painted along the alpha edge of the layer.
    /// This is what makes a flat 2D character read as a lit volume.
    RimLight {
        /// Light direction in degrees (0 = right, 90 = down).
        angle_degrees: f32,
        /// Rim thickness in pixels.
        width: f32,
        /// Rim colour.
        color: [u8; 4],
        /// 0..1 strength.
        intensity: f32,
    },
    /// Soft, wide shadow offset from the layer's own alpha.
    SoftShadow {
        dx: f32,
        dy: f32,
        blur: f32,
        /// Shadow tint (e.g. cool blue for skin in shade).
        color: [u8; 4],
        opacity: f32,
    },
    /// Multiply a vertical/horizontal gradient over the layer for grounded
    /// falloff (fake ambient occlusion on the lower body).
    DirectionalFade {
        /// 0 = top→bottom, 90 = left→right.
        angle_degrees: f32,
        /// Fraction of the layer the fade spans.
        span: f32,
        /// Colour at the dark end (with alpha).
        color: [u8; 4],
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimatedScalar {
    pub from: f32,
    pub to: f32,
    pub start: f64,
    pub duration: f64,
}
impl AnimatedScalar {
    pub fn evaluate(self, time: f64) -> f32 {
        if !time.is_finite() || !self.start.is_finite() || !self.duration.is_finite() {
            return self.from;
        }
        if self.duration <= 0.0 {
            return if time >= self.start {
                self.to
            } else {
                self.from
            };
        }
        let t = ((time - self.start) / self.duration).clamp(0.0, 1.0) as f32;
        self.from + (self.to - self.from) * t
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutomationKeyframe {
    pub time_seconds: f64,
    pub value: f32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct EffectAutomation {
    pub property: String,
    pub keyframes: Vec<AutomationKeyframe>,
}
impl EffectAutomation {
    pub fn evaluate(&self, time: f64) -> Option<f32> {
        if self.keyframes.is_empty() || !time.is_finite() {
            return None;
        }
        let mut keys = self.keyframes.clone();
        keys.sort_by(|a, b| a.time_seconds.total_cmp(&b.time_seconds));
        if time <= keys[0].time_seconds {
            return Some(keys[0].value);
        }
        for pair in keys.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if time <= b.time_seconds {
                let span = b.time_seconds - a.time_seconds;
                let t = if span <= f64::EPSILON {
                    1.0
                } else {
                    ((time - a.time_seconds) / span).clamp(0.0, 1.0) as f32
                };
                return Some(a.value + (b.value - a.value) * t);
            }
        }
        keys.last().map(|k| k.value)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct AnimatedEffect {
    pub effect: Effect,
    pub automation: Vec<EffectAutomation>,
}
impl AnimatedEffect {
    pub fn evaluate(&self, time: f64) -> Effect {
        let mut e = self.effect.clone();
        for a in &self.automation {
            if let Some(v) = a.evaluate(time) {
                set_effect_parameter(&mut e, &a.property, v);
            }
        }
        e
    }
}
pub fn supports_automation_property(effect: &Effect, property: &str) -> bool {
    match effect {
        Effect::GaussianBlur { .. } => matches!(property, "radius"),
        Effect::MotionBlur { .. } => matches!(property, "angle_degrees" | "distance"),
        Effect::DropShadow { .. } | Effect::InnerShadow { .. } => {
            matches!(property, "dx" | "dy" | "blur" | "opacity")
        }
        Effect::Glow { .. } => matches!(property, "radius" | "intensity"),
        Effect::HueSaturation { .. } => {
            matches!(property, "hue_degrees" | "saturation" | "brightness")
        }
        Effect::Exposure { .. } => property == "stops",
        Effect::Contrast { .. } => matches!(property, "amount" | "pivot"),
        Effect::Vignette { .. } => matches!(property, "amount" | "radius" | "softness"),
        Effect::Grain { .. } => property == "amount",
        Effect::Pixelate { .. } => property == "block_size",
        Effect::WaveDistortion { .. } => matches!(property, "amplitude" | "wavelength" | "phase"),
        Effect::ChromaticAberration { .. } => matches!(property, "amount" | "angle_degrees"),
        Effect::DisplacementMap { .. } => property == "amount",
        Effect::RimLight { .. } => matches!(property, "angle_degrees" | "width" | "intensity"),
        Effect::SoftShadow { .. } => matches!(property, "dx" | "dy" | "blur" | "opacity"),
        Effect::DirectionalFade { .. } => matches!(property, "angle_degrees" | "span"),
    }
}
fn set_effect_parameter(e: &mut Effect, p: &str, v: f32) {
    match (e, p) {
        (Effect::GaussianBlur { radius }, "radius") => *radius = v.max(0.0),
        (Effect::MotionBlur { angle_degrees, .. }, "angle_degrees") => *angle_degrees = v,
        (Effect::MotionBlur { distance, .. }, "distance") => *distance = v,
        (Effect::DropShadow { dx, .. }, "dx") | (Effect::InnerShadow { dx, .. }, "dx") => *dx = v,
        (Effect::DropShadow { dy, .. }, "dy") | (Effect::InnerShadow { dy, .. }, "dy") => *dy = v,
        (Effect::DropShadow { blur, .. }, "blur") | (Effect::InnerShadow { blur, .. }, "blur") => {
            *blur = v.max(0.0)
        }
        (Effect::DropShadow { opacity, .. }, "opacity")
        | (Effect::InnerShadow { opacity, .. }, "opacity") => *opacity = v.clamp(0.0, 1.0),
        (Effect::Glow { radius, .. }, "radius") => *radius = v.max(0.0),
        (Effect::Glow { intensity, .. }, "intensity") => *intensity = v.max(0.0),
        (Effect::HueSaturation { hue_degrees, .. }, "hue_degrees") => *hue_degrees = v,
        (Effect::HueSaturation { saturation, .. }, "saturation") => *saturation = v.max(0.0),
        (Effect::HueSaturation { brightness, .. }, "brightness") => *brightness = v,
        (Effect::Exposure { stops }, "stops") => *stops = v,
        (Effect::Contrast { amount, .. }, "amount") => *amount = v.max(0.0),
        (Effect::Contrast { pivot, .. }, "pivot") => *pivot = v.clamp(0.0, 1.0),
        (Effect::Vignette { amount, .. }, "amount") => *amount = v.clamp(0.0, 1.0),
        (Effect::Vignette { radius, .. }, "radius") => *radius = v.max(0.0),
        (Effect::Vignette { softness, .. }, "softness") => *softness = v.max(0.001),
        (Effect::Grain { amount, .. }, "amount") => *amount = v.clamp(0.0, 1.0),
        (Effect::Pixelate { block_size }, "block_size") => *block_size = v.max(1.0).round() as u32,
        (Effect::WaveDistortion { amplitude, .. }, "amplitude") => *amplitude = v,
        (Effect::WaveDistortion { wavelength, .. }, "wavelength") => *wavelength = v,
        (Effect::WaveDistortion { phase, .. }, "phase") => *phase = v,
        (Effect::ChromaticAberration { amount, .. }, "amount") => *amount = v.max(0.0),
        (Effect::ChromaticAberration { angle_degrees, .. }, "angle_degrees") => *angle_degrees = v,
        (Effect::DisplacementMap { amount, .. }, "amount") => *amount = v.max(0.0),
        (Effect::RimLight { angle_degrees, .. }, "angle_degrees") => *angle_degrees = v,
        (Effect::RimLight { width, .. }, "width") => *width = v.max(0.0),
        (Effect::RimLight { intensity, .. }, "intensity") => *intensity = v.clamp(0.0, 1.0),
        (Effect::SoftShadow { dx, .. }, "dx") => *dx = v,
        (Effect::SoftShadow { dy, .. }, "dy") => *dy = v,
        (Effect::SoftShadow { blur, .. }, "blur") => *blur = v.max(0.0),
        (Effect::SoftShadow { opacity, .. }, "opacity") => *opacity = v.clamp(0.0, 1.0),
        (Effect::DirectionalFade { angle_degrees, .. }, "angle_degrees") => *angle_degrees = v,
        (Effect::DirectionalFade { span, .. }, "span") => *span = v.max(0.01),
        _ => {}
    }
}
pub trait EffectBackend: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn apply_effect(&self, image: &mut RgbaImage, effect: &Effect, time_seconds: f64)
        -> Result<()>;
}
#[derive(Debug, Clone, Copy, Default)]
pub struct CpuEffectBackend;
impl EffectBackend for CpuEffectBackend {
    fn backend_name(&self) -> &'static str {
        "cpu"
    }
    fn apply_effect(&self, image: &mut RgbaImage, effect: &Effect, _time: f64) -> Result<()> {
        apply_effect(image, effect);
        Ok(())
    }
}
/// Declarative custom shader request. Shader source is backend-owned (for
/// example WGSL); the core never evaluates arbitrary host-language code.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomShaderSpec {
    pub id: String,
    pub source: String,
    pub entry_point: String,
    pub parameters: BTreeMap<String, f32>,
}
/// Custom shader execution is intentionally an explicit GPU capability.
pub trait CustomShaderBackend: Send + Sync {
    fn execute_custom_shader(
        &self,
        image: &mut RgbaImage,
        shader: &CustomShaderSpec,
        time_seconds: f64,
    ) -> Result<()>;
}
/// GPU adapter contract for wgpu/Vulkan/Metal implementations.
pub trait GpuEffectBackend: EffectBackend + CustomShaderBackend {
    fn device_name(&self) -> &str;
    fn supports_effect(&self, effect: &Effect) -> bool;
}
#[derive(Debug, Default)]
pub struct RenderTargetPool {
    targets: HashMap<(u32, u32), Vec<RgbaImage>>,
    retained: usize,
    max_retained: usize,
}
impl RenderTargetPool {
    pub fn with_limit(max_retained: usize) -> Self {
        Self {
            targets: HashMap::new(),
            retained: 0,
            max_retained,
        }
    }
    pub fn acquire(&mut self, w: u32, h: u32) -> RgbaImage {
        if let Some(v) = self.targets.get_mut(&(w, h)) {
            if let Some(mut img) = v.pop() {
                self.retained = self.retained.saturating_sub(1);
                for pixel in img.pixels_mut() {
                    *pixel = Rgba([0, 0, 0, 0]);
                }
                return img;
            }
        }
        RgbaImage::new(w, h)
    }
    pub fn release(&mut self, img: RgbaImage) {
        if self.retained >= self.max_retained {
            return;
        }
        let key = img.dimensions();
        self.targets.entry(key).or_default().push(img);
        self.retained += 1;
    }
    pub fn retained(&self) -> usize {
        self.retained
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct EffectChain {
    pub effects: Vec<Effect>,
    pub animated: Vec<AnimatedEffect>,
}
impl EffectChain {
    pub fn new(effects: Vec<Effect>) -> Self {
        Self {
            effects,
            animated: Vec::new(),
        }
    }
    /// True when there is nothing to apply.
    pub fn is_empty(&self) -> bool {
        self.effects.is_empty() && self.animated.is_empty()
    }
    pub fn with_animated(mut self, effects: Vec<AnimatedEffect>) -> Self {
        self.animated = effects;
        self
    }
    pub fn apply(&self, image: &mut RgbaImage, time: f64) {
        let backend = CpuEffectBackend;
        let _ = self.apply_with_backend(image, time, &backend);
    }
    pub fn apply_with_backend(
        &self,
        image: &mut RgbaImage,
        time: f64,
        backend: &dyn EffectBackend,
    ) -> Result<()> {
        for e in &self.effects {
            backend.apply_effect(image, e, time)?;
        }
        for e in &self.animated {
            let current = e.evaluate(time);
            backend.apply_effect(image, &current, time)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub enum GraphNode {
    Source(Arc<RgbaImage>),
    Composite {
        bottom: String,
        top: String,
        params: CompositeParams,
    },
    Mask {
        source: String,
        matte: String,
        mode: MaskMode,
    },
    Effects {
        input: String,
        chain: EffectChain,
    },
    Transition {
        from: String,
        to: String,
        progress: f32,
        kind: Transition,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    Crossfade,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
}
#[derive(Debug, Clone, Default)]
pub struct CompositingGraph {
    nodes: BTreeMap<String, GraphNode>,
    output: Option<String>,
}
impl CompositingGraph {
    pub fn add(&mut self, id: impl Into<String>, node: GraphNode) -> Result<()> {
        let id = id.into();
        if id.trim().is_empty() {
            bail!("compositing node id cannot be empty");
        }
        if self.nodes.insert(id.clone(), node).is_some() {
            bail!("duplicate compositing node '{id}'");
        }
        Ok(())
    }
    pub fn set_output(&mut self, id: impl Into<String>) {
        self.output = Some(id.into());
    }
    pub fn validate(&self) -> Result<()> {
        let output = self
            .output
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("compositing graph has no output"))?;
        if !self.nodes.contains_key(output) {
            bail!("compositing output '{output}' does not exist");
        }
        fn visit(
            id: &str,
            nodes: &BTreeMap<String, GraphNode>,
            visiting: &mut HashSet<String>,
            done: &mut HashSet<String>,
        ) -> Result<()> {
            if done.contains(id) {
                return Ok(());
            }
            if !visiting.insert(id.to_string()) {
                bail!("cycle detected at compositing node '{id}'");
            }
            let node = nodes
                .get(id)
                .ok_or_else(|| anyhow::anyhow!("unknown compositing node '{id}'"))?;
            let deps: Vec<&str> = match node {
                GraphNode::Source(_) => vec![],
                GraphNode::Composite { bottom, top, .. } => vec![bottom, top],
                GraphNode::Mask { source, matte, .. } => vec![source, matte],
                GraphNode::Effects { input, .. } => vec![input],
                GraphNode::Transition { from, to, .. } => vec![from, to],
            };
            for dep in deps {
                visit(dep, nodes, visiting, done)?;
            }
            visiting.remove(id);
            done.insert(id.to_string());
            Ok(())
        }
        visit(
            output,
            &self.nodes,
            &mut HashSet::new(),
            &mut HashSet::new(),
        )
    }
    pub fn render(&self, time_seconds: f64) -> Result<Arc<RgbaImage>> {
        self.validate()?;
        let mut cache = HashMap::<String, Arc<RgbaImage>>::new();
        fn eval(
            id: &str,
            graph: &CompositingGraph,
            cache: &mut HashMap<String, Arc<RgbaImage>>,
            time: f64,
        ) -> Result<Arc<RgbaImage>> {
            if let Some(v) = cache.get(id) {
                return Ok(v.clone());
            }
            let node = graph
                .nodes
                .get(id)
                .ok_or_else(|| anyhow::anyhow!("unknown node '{id}'"))?;
            let result = match node {
                GraphNode::Source(img) => img.clone(),
                GraphNode::Composite {
                    bottom,
                    top,
                    params,
                } => {
                    let mut dst = (*eval(bottom, graph, cache, time)?).clone();
                    let src = eval(top, graph, cache, time)?;
                    composite(&mut dst, &src, *params);
                    Arc::new(dst)
                }
                GraphNode::Mask {
                    source,
                    matte,
                    mode,
                } => {
                    let mut dst = (*eval(source, graph, cache, time)?).clone();
                    let m = eval(matte, graph, cache, time)?;
                    apply_mask(&mut dst, &m, *mode);
                    Arc::new(dst)
                }
                GraphNode::Effects { input, chain } => {
                    let mut dst = (*eval(input, graph, cache, time)?).clone();
                    chain.apply(&mut dst, time);
                    Arc::new(dst)
                }
                GraphNode::Transition {
                    from,
                    to,
                    progress,
                    kind,
                } => {
                    let a = eval(from, graph, cache, time)?;
                    let b = eval(to, graph, cache, time)?;
                    Arc::new(transition(&a, &b, *progress, *kind))
                }
            };
            cache.insert(id.to_string(), result.clone());
            Ok(result)
        }
        eval(
            self.output.as_deref().unwrap(),
            self,
            &mut cache,
            time_seconds,
        )
    }
}

pub fn composite(dst: &mut RgbaImage, src: &RgbaImage, params: CompositeParams) {
    let opacity = params.opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 || dst.width() == 0 || dst.height() == 0 {
        return;
    }
    let w = dst.width().min(src.width());
    let h = dst.height().min(src.height());
    for y in 0..h {
        for x in 0..w {
            let d = dst.get_pixel(x, y).0;
            let s = src.get_pixel(x, y).0;
            let sa = s[3] as f32 / 255.0 * opacity;
            let da = d[3] as f32 / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let mut out = [0u8; 4];
            let blend = |cb: f32, cs: f32| blend_channel(cb, cs, params.blend);
            let oa = sa + da * (1.0 - sa);
            for c in 0..3 {
                let cb = d[c] as f32 / 255.0;
                let cs = s[c] as f32 / 255.0;
                let b = blend(cb, cs);
                let prem = (1.0 - sa) * da * cb + (1.0 - da) * sa * cs + sa * da * b;
                out[c] = (if oa > 1e-8 { prem / oa } else { 0.0 })
                    .clamp(0.0, 1.0)
                    .mul_add(255.0, 0.5) as u8;
            }
            out[3] = (oa.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            dst.put_pixel(x, y, Rgba(out));
        }
    }
}
fn blend_channel(b: f32, s: f32, m: BlendMode) -> f32 {
    match m {
        BlendMode::Normal => s,
        BlendMode::Multiply => b * s,
        BlendMode::Screen => 1.0 - (1.0 - b) * (1.0 - s),
        BlendMode::Overlay => {
            if b <= 0.5 {
                2.0 * b * s
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            }
        }
        BlendMode::Darken => b.min(s),
        BlendMode::Lighten => b.max(s),
        BlendMode::Add => (b + s).min(1.0),
        BlendMode::Subtract => (b - s).max(0.0),
        BlendMode::Difference => (b - s).abs(),
        BlendMode::Exclusion => b + s - 2.0 * b * s,
        BlendMode::HardLight => {
            if s <= 0.5 {
                2.0 * b * s
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - s)
            }
        }
        BlendMode::SoftLight => {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                b + (2.0 * s - 1.0) * (soft_d(b) - b)
            }
        }
        BlendMode::ColorDodge => {
            if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }
        BlendMode::ColorBurn => {
            if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }
    }
    .clamp(0.0, 1.0)
}
fn soft_d(x: f32) -> f32 {
    if x <= 0.25 {
        ((16.0 * x - 12.0) * x + 4.0) * x
    } else {
        x.sqrt()
    }
}

pub fn apply_mask(image: &mut RgbaImage, matte: &RgbaImage, mode: MaskMode) {
    let w = image.width();
    let h = image.height();
    for y in 0..h {
        for x in 0..w {
            let a = image.get_pixel(x, y).0;
            let m = if x < matte.width() && y < matte.height() {
                matte.get_pixel(x, y).0
            } else {
                [0, 0, 0, 0]
            };
            let lum = (0.2126 * m[0] as f32 + 0.7152 * m[1] as f32 + 0.0722 * m[2] as f32) / 255.0;
            let k = match mode {
                MaskMode::Alpha => m[3] as f32 / 255.0,
                MaskMode::Luminance => lum,
                MaskMode::InvertedAlpha => 1.0 - m[3] as f32 / 255.0,
                MaskMode::InvertedLuminance => 1.0 - lum,
            };
            image.put_pixel(
                x,
                y,
                Rgba([
                    a[0],
                    a[1],
                    a[2],
                    (a[3] as f32 * k).round().clamp(0.0, 255.0) as u8,
                ]),
            );
        }
    }
}

pub fn apply_effect(img: &mut RgbaImage, effect: &Effect) {
    match *effect {
        Effect::GaussianBlur { radius } => blur(img, radius.clamp(0.0, 64.0)),
        Effect::MotionBlur {
            angle_degrees,
            distance,
            samples,
        } => motion_blur(img, angle_degrees, distance, samples),
        Effect::DropShadow {
            dx,
            dy,
            blur: radius,
            color,
            opacity,
        } => shadow(img, dx, dy, radius, color, opacity, false),
        Effect::InnerShadow {
            dx,
            dy,
            blur: radius,
            color,
            opacity,
        } => shadow(img, dx, dy, radius, color, opacity, true),
        Effect::Glow {
            radius,
            color,
            intensity,
        } => glow(img, radius, color, intensity),
        Effect::HueSaturation {
            hue_degrees,
            saturation,
            brightness,
        } => hue_sat(img, hue_degrees, saturation, brightness),
        Effect::Exposure { stops } => {
            let gain = 2.0f32.powf(stops.clamp(-16.0, 16.0));
            map_rgb(img, |v| v * gain)
        }
        Effect::Contrast { amount, pivot } => {
            let a = amount.max(0.0);
            let p = pivot.clamp(0.0, 1.0);
            map_rgb(img, |v| (v - p) * a + p)
        }
        Effect::Vignette {
            amount,
            radius,
            softness,
        } => vignette(img, amount, radius, softness),
        Effect::Grain { amount, seed } => grain(img, amount, seed),
        Effect::Pixelate { block_size } => pixelate(img, block_size.max(1)),
        Effect::WaveDistortion {
            amplitude,
            wavelength,
            phase,
            horizontal,
        } => wave(img, amplitude, wavelength, phase, horizontal),
        Effect::ChromaticAberration {
            amount,
            angle_degrees,
        } => chromatic(img, amount, angle_degrees),
        Effect::DisplacementMap { amount, seed } => displacement_map(img, amount, seed),
        Effect::RimLight {
            angle_degrees,
            width,
            color,
            intensity,
        } => rim_light(img, angle_degrees, width, color, intensity),
        Effect::SoftShadow {
            dx,
            dy,
            blur: radius,
            color,
            opacity,
        } => shadow(img, dx, dy, radius, color, opacity, false),
        Effect::DirectionalFade {
            angle_degrees,
            span,
            color,
        } => directional_fade(img, angle_degrees, span, color),
    }
}

/// Paint a directional rim light along the alpha edge of the layer.
///
/// The alpha silhouette is sampled along the light direction; pixels whose
/// neighbour toward the light is transparent sit on the lit rim, so they pick
/// up the rim colour. This is the cheapest way to make flat art look lit.
fn rim_light(img: &mut RgbaImage, angle_degrees: f32, width: f32, color: [u8; 4], intensity: f32) {
    let width = width.clamp(0.0, 64.0);
    if width <= 0.0 || intensity <= 0.0 {
        return;
    }
    let src = img.clone();
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    let rad = angle_degrees.to_radians();
    let (s, c) = rad.sin_cos();
    // Step direction pointing *toward* the light: x = cos, y = sin.
    let (lx, ly) = (c, s);
    let steps = width.ceil().max(1.0) as i32;
    let tint = [
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
    ];
    let base_alpha = color[3] as f32 / 255.0 * intensity.clamp(0.0, 1.0);

    for y in 0..h {
        for x in 0..w {
            let a = src.get_pixel(x, y).0[3] as f32 / 255.0;
            if a <= 0.01 {
                continue;
            }
            // Walk toward the light; the nearest fully transparent sample
            // gives the rim distance.
            let mut edge_distance = None;
            for s in 1..=steps {
                let sx = x as f32 + lx * s as f32;
                let sy = y as f32 + ly * s as f32;
                if sx < 0.0 || sy < 0.0 || sx >= w as f32 || sy >= h as f32 {
                    edge_distance = Some(s as f32);
                    break;
                }
                if src.get_pixel(sx as u32, sy as u32).0[3] == 0 {
                    edge_distance = Some(s as f32);
                    break;
                }
            }
            let Some(d) = edge_distance else { continue };
            // Strongest right at the edge, fading inward over `width`.
            let falloff = (1.0 - d / (width + 1.0)).clamp(0.0, 1.0);
            let add = base_alpha * falloff * falloff;
            if add <= 0.0 {
                continue;
            }
            let p = img.get_pixel_mut(x, y);
            let dst = [
                p.0[0] as f32 / 255.0,
                p.0[1] as f32 / 255.0,
                p.0[2] as f32 / 255.0,
            ];
            for c in 0..3 {
                // Screen-ish light add so highlights never clip to flat white.
                let lit = dst[c] + (1.0 - dst[c]) * tint[c] * add;
                p.0[c] = (lit.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
}

/// Multiply a linear gradient over the layer to ground it in shadow.
fn directional_fade(img: &mut RgbaImage, angle_degrees: f32, span: f32, color: [u8; 4]) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    let span = span.clamp(0.01, 4.0);
    let rad = angle_degrees.to_radians();
    let (dy, dx) = rad.sin_cos();
    // Project each pixel onto the fade axis, normalized to 0..1 across the
    // image, then remapped so the colour peaks at the far end.
    let extent = (w as f32 * dx.abs() + h as f32 * dy.abs()).max(1.0);
    let tint = [
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
    ];
    let max_alpha = color[3] as f32 / 255.0;
    for y in 0..h {
        for x in 0..w {
            let proj = (x as f32 * dx + y as f32 * dy) / extent;
            let t = ((proj - (1.0 - span)) / span).clamp(0.0, 1.0);
            let a = t * max_alpha;
            if a <= 0.0 {
                continue;
            }
            let p = img.get_pixel_mut(x, y);
            for c in 0..3 {
                let dst = p.0[c] as f32 / 255.0;
                let mixed = dst * (1.0 - a) + dst * tint[c] * a;
                p.0[c] = (mixed.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
}
fn map_rgb(img: &mut RgbaImage, mut f: impl FnMut(f32) -> f32) {
    for p in img.pixels_mut() {
        for channel in p.0.iter_mut() {
            *channel = (f((*channel as f32) / 255.0).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
}
fn blur(img: &mut RgbaImage, r: f32) {
    let rad = r.ceil() as i32;
    if rad == 0 {
        return;
    }
    let src = img.clone();
    let sigma = (r.max(0.5) / 2.0).max(0.5);
    let weights: Vec<f32> = (-rad..=rad)
        .map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp())
        .collect();
    let sum: f32 = weights.iter().sum();
    let mut tmp = src.clone();
    let (w, h) = img.dimensions();
    for y in 0..h {
        for x in 0..w {
            let mut a = [0.0; 4];
            for (k, dx) in (-rad..=rad).enumerate() {
                let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                let p = src.get_pixel(xx, y).0;
                for (ca, pa) in a.iter_mut().zip(p.iter()) {
                    *ca += *pa as f32 * weights[k];
                }
            }
            for ca in a.iter_mut() {
                *ca /= sum;
            }
            tmp.put_pixel(x, y, Rgba(a.map(|v| v.round() as u8)));
        }
    }
    let src = tmp;
    for y in 0..h {
        for x in 0..w {
            let mut a = [0.0; 4];
            for (k, dy) in (-rad..=rad).enumerate() {
                let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                let p = src.get_pixel(x, yy).0;
                for (ca, pa) in a.iter_mut().zip(p.iter()) {
                    *ca += *pa as f32 * weights[k];
                }
            }
            for ca in a.iter_mut() {
                *ca /= sum;
            }
            img.put_pixel(x, y, Rgba(a.map(|v| v.round() as u8)));
        }
    }
}
fn motion_blur(img: &mut RgbaImage, angle: f32, distance: f32, samples: u8) {
    let src = img.clone();
    let n = samples.clamp(2, 32) as usize;
    let (w, h) = img.dimensions();
    let a = angle.to_radians();
    let dx = a.cos() * distance;
    let dy = a.sin() * distance;
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0; 4];
            for i in 0..n {
                let t = i as f32 / (n - 1) as f32 - 0.5;
                let xx = (x as f32 + t * dx).round().clamp(0.0, (w - 1) as f32) as u32;
                let yy = (y as f32 + t * dy).round().clamp(0.0, (h - 1) as f32) as u32;
                let p = src.get_pixel(xx, yy).0;
                for c in 0..4 {
                    acc[c] += p[c] as f32 / n as f32;
                }
            }
            img.put_pixel(x, y, Rgba(acc.map(|v| v.round() as u8)));
        }
    }
}
fn shifted_alpha(src: &RgbaImage, dx: f32, dy: f32) -> RgbaImage {
    let mut out = RgbaImage::new(src.width(), src.height());
    for y in 0..src.height() {
        for x in 0..src.width() {
            let xx = (x as f32 - dx).round() as i32;
            let yy = (y as f32 - dy).round() as i32;
            if xx >= 0 && yy >= 0 && xx < src.width() as i32 && yy < src.height() as i32 {
                out.put_pixel(x, y, *src.get_pixel(xx as u32, yy as u32));
            }
        }
    }
    out
}
fn source_over_pixel(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    if oa <= 1e-8 {
        return [0, 0, 0, 0];
    }
    let mut out = [0; 4];
    for c in 0..3 {
        let v = (src[c] as f32 / 255.0 * sa + dst[c] as f32 / 255.0 * da * (1.0 - sa)) / oa;
        out[c] = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
    out[3] = (oa * 255.0 + 0.5) as u8;
    out
}
fn shadow(
    img: &mut RgbaImage,
    dx: f32,
    dy: f32,
    r: f32,
    color: [u8; 4],
    opacity: f32,
    inner: bool,
) {
    let original = img.clone();
    let mut alpha = shifted_alpha(&original, dx, dy);
    blur(&mut alpha, r);
    for y in 0..img.height() {
        for x in 0..img.width() {
            let src = original.get_pixel(x, y).0;
            let a = alpha.get_pixel(x, y).0[3] as f32 / 255.0;
            let mask = if inner {
                src[3] as f32 / 255.0 * (1.0 - a)
            } else {
                a
            };
            let sa = (mask * opacity.clamp(0.0, 1.0) * color[3] as f32 / 255.0).clamp(0.0, 1.0);
            let shadow = [color[0], color[1], color[2], (sa * 255.0 + 0.5) as u8];
            let out = if inner {
                source_over_pixel(src, shadow)
            } else {
                source_over_pixel(shadow, src)
            };
            img.put_pixel(x, y, Rgba(out));
        }
    }
}
fn glow(img: &mut RgbaImage, r: f32, color: [u8; 4], intensity: f32) {
    let original = img.clone();
    let mut halo = original.clone();
    blur(&mut halo, r);
    for p in halo.pixels_mut() {
        let a = (p.0[3] as f32 * intensity.max(0.0) * color[3] as f32 / 255.0).clamp(0.0, 255.0);
        p.0 = [color[0], color[1], color[2], a as u8];
    }
    let mut out = halo;
    composite(&mut out, &original, CompositeParams::default());
    *img = out;
}
fn hue_sat(img: &mut RgbaImage, h: f32, s: f32, b: f32) {
    let rot = h.to_radians();
    let (sn, cs) = rot.sin_cos();
    for p in img.pixels_mut() {
        let r = p.0[0] as f32 / 255.0;
        let g = p.0[1] as f32 / 255.0;
        let bl = p.0[2] as f32 / 255.0;
        let y = 0.299 * r + 0.587 * g + 0.114 * bl;
        let i = 0.596 * r - 0.274 * g - 0.322 * bl;
        let q = 0.211 * r - 0.523 * g + 0.312 * bl;
        let ni = i * cs - q * sn;
        let nq = i * sn + q * cs;
        let sat = s.max(0.0);
        let gain = 2.0f32.powf(b.clamp(-8.0, 8.0));
        let vals = [
            (y + 0.956 * ni + 0.621 * nq) * sat * gain + y * (1.0 - sat),
            (y - 0.272 * ni - 0.647 * nq) * sat * gain + y * (1.0 - sat),
            (y - 1.106 * ni + 1.703 * nq) * sat * gain + y * (1.0 - sat),
        ];
        for c in 0..3 {
            p.0[c] = (vals[c].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
}
fn vignette(img: &mut RgbaImage, amount: f32, radius: f32, soft: f32) {
    let (w, h) = img.dimensions();
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let maxd = (cx * cx + cy * cy).sqrt().max(1.0);
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / maxd;
            let t = ((d - radius.max(0.0)) / (soft.max(0.001))).clamp(0.0, 1.0);
            let k = 1.0 - amount.clamp(0.0, 1.0) * t * t * (3.0 - 2.0 * t);
            let p = img.get_pixel_mut(x, y);
            for channel in p.0.iter_mut() {
                let v = *channel;
                *channel = (v as f32 * k).round() as u8;
            }
        }
    }
}
fn grain(img: &mut RgbaImage, amount: f32, seed: u64) {
    let mut s = seed.max(1);
    for p in img.pixels_mut() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let n = ((s & 0xffff) as f32 / 65535.0 - 0.5) * amount.clamp(0.0, 1.0) * 255.0;
        for channel in p.0.iter_mut() {
            let v = *channel;
            *channel = (v as f32 + n).clamp(0.0, 255.0) as u8;
        }
    }
}
fn pixelate(img: &mut RgbaImage, size: u32) {
    if size <= 1 {
        return;
    }
    let src = img.clone();
    let (w, h) = img.dimensions();
    for by in (0..h).step_by(size as usize) {
        for bx in (0..w).step_by(size as usize) {
            let ex = (bx + size).min(w);
            let ey = (by + size).min(h);
            let mut a = [0u64; 4];
            let mut n = 0u64;
            for y in by..ey {
                for x in bx..ex {
                    let p = src.get_pixel(x, y).0;
                    for c in 0..4 {
                        a[c] += p[c] as u64;
                    }
                    n += 1;
                }
            }
            let p = Rgba(a.map(|v| (v / n.max(1)) as u8));
            for y in by..ey {
                for x in bx..ex {
                    img.put_pixel(x, y, p);
                }
            }
        }
    }
}
fn wave(img: &mut RgbaImage, amp: f32, wavelength: f32, phase: f32, horizontal: bool) {
    if wavelength.abs() < 0.001 {
        return;
    }
    let src = img.clone();
    let (w, h) = img.dimensions();
    for y in 0..h {
        for x in 0..w {
            let shift = amp
                * ((if horizontal { y } else { x }) as f32 / wavelength * std::f32::consts::TAU
                    + phase)
                    .sin();
            let (sx, sy) = if horizontal {
                ((x as f32 + shift).round() as i32, y as i32)
            } else {
                (x as i32, (y as f32 + shift).round() as i32)
            };
            let p = if sx >= 0 && sy >= 0 && sx < w as i32 && sy < h as i32 {
                *src.get_pixel(sx as u32, sy as u32)
            } else {
                Rgba([0, 0, 0, 0])
            };
            img.put_pixel(x, y, p);
        }
    }
}
fn displacement_map(img: &mut RgbaImage, amount: f32, seed: u64) {
    let src = img.clone();
    let (w, h) = img.dimensions();
    let amp = amount.clamp(0.0, 128.0);
    for y in 0..h {
        for x in 0..w {
            let mut n = seed
                ^ (x as u64).wrapping_mul(0x9E3779B185EBCA87)
                ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F);
            n ^= n >> 30;
            n = n.wrapping_mul(0xBF58476D1CE4E5B9);
            n ^= n >> 27;
            n = n.wrapping_mul(0x94D049BB133111EB);
            n ^= n >> 31;
            let dx = ((n & 0xffff) as f32 / 32767.5 - 1.0) * amp;
            let dy = (((n >> 16) & 0xffff) as f32 / 32767.5 - 1.0) * amp;
            let sx = (x as f32 + dx)
                .round()
                .clamp(0.0, (w.saturating_sub(1)) as f32) as u32;
            let sy = (y as f32 + dy)
                .round()
                .clamp(0.0, (h.saturating_sub(1)) as f32) as u32;
            img.put_pixel(x, y, *src.get_pixel(sx, sy));
        }
    }
}
fn chromatic(img: &mut RgbaImage, amount: f32, angle: f32) {
    let src = img.clone();
    let (w, h) = img.dimensions();
    let a = angle.to_radians();
    let dx = a.cos() * amount;
    let dy = a.sin() * amount;
    for y in 0..h {
        for x in 0..w {
            let sample = |ox: f32, oy: f32, c: usize| {
                let sx = (x as f32 + ox).round().clamp(0.0, (w - 1) as f32) as u32;
                let sy = (y as f32 + oy).round().clamp(0.0, (h - 1) as f32) as u32;
                src.get_pixel(sx, sy).0[c]
            };
            let p = img.get_pixel_mut(x, y);
            p.0[0] = sample(dx, dy, 0);
            p.0[1] = sample(0.0, 0.0, 1);
            p.0[2] = sample(-dx, -dy, 2);
        }
    }
}

pub fn transition(a: &RgbaImage, b: &RgbaImage, progress: f32, kind: Transition) -> RgbaImage {
    let p = progress.clamp(0.0, 1.0);
    let w = a.width().max(b.width());
    let h = a.height().max(b.height());
    let mut out = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let pa = if x < a.width() && y < a.height() {
                *a.get_pixel(x, y)
            } else {
                Rgba([0, 0, 0, 0])
            };
            let pb = if x < b.width() && y < b.height() {
                *b.get_pixel(x, y)
            } else {
                Rgba([0, 0, 0, 0])
            };
            let use_b = match kind {
                Transition::Crossfade => false,
                Transition::WipeLeft => (x as f32 / w.max(1) as f32) < p,
                Transition::WipeRight => (x as f32 / w.max(1) as f32) > 1.0 - p,
                Transition::WipeUp => (y as f32 / h.max(1) as f32) < p,
                Transition::WipeDown => (y as f32 / h.max(1) as f32) > 1.0 - p,
            };
            let px = if kind == Transition::Crossfade {
                let mut v = [0; 4];
                for c in 0..4 {
                    v[c] = (pa.0[c] as f32 * (1.0 - p) + pb.0[c] as f32 * p).round() as u8;
                }
                Rgba(v)
            } else if use_b {
                pb
            } else {
                pa
            };
            out.put_pixel(x, y, px);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_composite_respects_opacity() {
        let mut d = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 255, 255]));
        let s = RgbaImage::from_pixel(1, 1, Rgba([255, 0, 0, 255]));
        composite(
            &mut d,
            &s,
            CompositeParams {
                opacity: 0.5,
                blend: BlendMode::Normal,
            },
        );
        let p = d.get_pixel(0, 0).0;
        assert!(p[0] >= 127 && p[0] <= 128);
        assert!(p[2] >= 127 && p[2] <= 128);
    }
    #[test]
    fn multiply_blend_is_applied() {
        let mut d = RgbaImage::from_pixel(1, 1, Rgba([128, 128, 128, 255]));
        let s = RgbaImage::from_pixel(1, 1, Rgba([128, 255, 255, 255]));
        composite(
            &mut d,
            &s,
            CompositeParams {
                opacity: 1.0,
                blend: BlendMode::Multiply,
            },
        );
        assert!(d.get_pixel(0, 0).0[0] >= 63 && d.get_pixel(0, 0).0[0] <= 65);
    }
    #[test]
    fn mask_multiplies_alpha() {
        let mut d = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 200]));
        let m = RgbaImage::from_pixel(1, 1, Rgba([255, 255, 255, 128]));
        apply_mask(&mut d, &m, MaskMode::Alpha);
        assert_eq!(d.get_pixel(0, 0).0[3], 100);
    }
    #[test]
    fn graph_rejects_cycles() {
        let img = Arc::new(RgbaImage::new(1, 1));
        let mut g = CompositingGraph::default();
        g.add(
            "a",
            GraphNode::Effects {
                input: "b".into(),
                chain: EffectChain::new(vec![]),
            },
        )
        .unwrap();
        g.add(
            "b",
            GraphNode::Effects {
                input: "a".into(),
                chain: EffectChain::new(vec![]),
            },
        )
        .unwrap();
        g.set_output("a");
        assert!(g.validate().is_err());
        drop(img);
    }
    #[test]
    fn transition_wipe_reveals_destination() {
        let a = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 255]));
        let b = RgbaImage::from_pixel(2, 1, Rgba([255, 0, 0, 255]));
        let o = transition(&a, &b, 0.5, Transition::WipeLeft);
        assert_eq!(o.get_pixel(0, 0).0[0], 255);
        assert_eq!(o.get_pixel(1, 0).0[0], 0);
    }
    #[test]
    fn displacement_map_is_seeded_and_deterministic() {
        let mut a = RgbaImage::from_fn(8, 8, |x, y| Rgba([x as u8 * 20, y as u8 * 20, 0, 255]));
        let mut b = a.clone();
        apply_effect(
            &mut a,
            &Effect::DisplacementMap {
                amount: 2.0,
                seed: 42,
            },
        );
        apply_effect(
            &mut b,
            &Effect::DisplacementMap {
                amount: 2.0,
                seed: 42,
            },
        );
        assert_eq!(a.as_raw(), b.as_raw());
    }

    #[test]
    fn effect_chain_automation_is_time_based() {
        let e = AnimatedEffect {
            effect: Effect::Exposure { stops: 0.0 },
            automation: vec![EffectAutomation {
                property: "stops".into(),
                keyframes: vec![
                    AutomationKeyframe {
                        time_seconds: 0.0,
                        value: 0.0,
                    },
                    AutomationKeyframe {
                        time_seconds: 2.0,
                        value: 2.0,
                    },
                ],
            }],
        };
        assert_eq!(e.evaluate(1.0), Effect::Exposure { stops: 1.0 });
    }
    #[test]
    fn render_target_pool_reuses_and_clears_matching_targets() {
        let mut pool = RenderTargetPool::with_limit(2);
        pool.release(RgbaImage::from_pixel(2, 3, Rgba([9, 9, 9, 9])));
        let target = pool.acquire(2, 3);
        assert_eq!(target.dimensions(), (2, 3));
        assert_eq!(target.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(pool.retained(), 0);
    }
    #[test]
    fn cpu_effects_are_deterministic_and_keep_dimensions() {
        let effects = vec![
            Effect::GaussianBlur { radius: 1.0 },
            Effect::MotionBlur {
                angle_degrees: 25.0,
                distance: 2.0,
                samples: 5,
            },
            Effect::DropShadow {
                dx: 1.0,
                dy: 1.0,
                blur: 1.0,
                color: [0, 0, 0, 180],
                opacity: 0.6,
            },
            Effect::InnerShadow {
                dx: 1.0,
                dy: 1.0,
                blur: 1.0,
                color: [0, 0, 0, 180],
                opacity: 0.6,
            },
            Effect::Glow {
                radius: 2.0,
                color: [255, 255, 255, 255],
                intensity: 0.5,
            },
            Effect::HueSaturation {
                hue_degrees: 15.0,
                saturation: 1.1,
                brightness: 0.1,
            },
            Effect::Exposure { stops: 0.2 },
            Effect::Contrast {
                amount: 1.2,
                pivot: 0.5,
            },
            Effect::Vignette {
                amount: 0.5,
                radius: 0.4,
                softness: 0.5,
            },
            Effect::Grain {
                amount: 0.1,
                seed: 42,
            },
            Effect::Pixelate { block_size: 2 },
            Effect::WaveDistortion {
                amplitude: 2.0,
                wavelength: 8.0,
                phase: 0.0,
                horizontal: true,
            },
            Effect::ChromaticAberration {
                amount: 1.0,
                angle_degrees: 0.0,
            },
            Effect::DisplacementMap {
                amount: 1.0,
                seed: 42,
            },
        ];
        for effect in effects {
            let mut a = RgbaImage::from_pixel(8, 8, Rgba([120, 80, 40, 255]));
            let mut b = a.clone();
            apply_effect(&mut a, &effect);
            apply_effect(&mut b, &effect);
            assert_eq!(a.dimensions(), (8, 8));
            assert_eq!(a.as_raw(), b.as_raw());
        }
    }
}
