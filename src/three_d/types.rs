//! Shared compiled types for the native 3D renderer.

use std::sync::Arc;

/// Procedural sky rendered behind native 3D geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkyKind {
    #[default]
    None,
    /// Deterministic hash-grid starfield.
    Stars,
    /// Starfield plus subtle procedural nebula haze.
    Space,
}

impl SkyKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" | "false" => Ok(Self::None),
            "stars" | "starfield" => Ok(Self::Stars),
            "space" | "cosmos" | "nebula" => Ok(Self::Space),
            other => Err(format!(
                "unsupported sky '{other}'; expected none, stars, or space"
            )),
        }
    }
}

/// Camera clipping + post-processing settings for the native 3D pass.
#[derive(Debug, Clone)]
pub struct Camera3dSettings {
    pub near: f32,
    pub far: f32,
    pub sky: SkyKind,
    pub sky_density: f32,
    pub sky_seed: u32,
    pub sky_nebula: f32,
    /// Bloom strength added after tone mapping (0 disables bloom).
    pub bloom: f32,
    /// Linear luminance above which pixels feed the bloom buffer.
    pub bloom_threshold: f32,
    /// Bloom blur radius in output pixels.
    pub bloom_radius: f32,
    /// Linear exposure multiplier applied before tone mapping.
    pub exposure: f32,
    /// Supersampling factor per axis (1 or 2).
    pub ssaa: u32,
}

impl Default for Camera3dSettings {
    fn default() -> Self {
        Self {
            near: 1.0,
            far: 20_000.0,
            sky: SkyKind::None,
            sky_density: 1.0,
            sky_seed: 1337,
            sky_nebula: 0.35,
            bloom: 0.0,
            bloom_threshold: 0.9,
            bloom_radius: 24.0,
            exposure: 1.0,
            ssaa: 1,
        }
    }
}

/// A linear-light RGBA texture sampled with bilinear filtering.
#[derive(Debug, Clone, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    /// Row-major linear RGBA samples.
    pub data: Vec<[f32; 4]>,
}

impl Texture {
    pub fn from_fn(width: u32, height: u32, f: impl Fn(u32, u32) -> [f32; 4]) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let mut data = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                data.push(f(x, y));
            }
        }
        Self {
            width: w,
            height: h,
            data,
        }
    }

    /// Bilinear sample with U wrapping (longitude seam) and V clamped.
    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        if self.data.is_empty() {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let w = self.width as i64;
        let h = self.height as i64;
        let u = u.rem_euclid(1.0) * self.width as f32 - 0.5;
        let v = v.clamp(0.0, 1.0) * (self.height.saturating_sub(1)) as f32;
        let x0 = u.floor() as i64;
        let y0 = v.floor() as i64;
        let tx = u - x0 as f32;
        let ty = v - y0 as f32;
        let at = |ix: i64, iy: i64| -> [f32; 4] {
            let cx = ix.rem_euclid(w) as usize;
            let cy = iy.clamp(0, h - 1) as usize;
            self.data[cy * self.width as usize + cx]
        };
        let p00 = at(x0, y0);
        let p10 = at(x0 + 1, y0);
        let p01 = at(x0, y0 + 1);
        let p11 = at(x0 + 1, y0 + 1);
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let top = p00[c] + (p10[c] - p00[c]) * tx;
            let bot = p01[c] + (p11[c] - p01[c]) * tx;
            out[c] = top + (bot - top) * ty;
        }
        out
    }
}

/// Material parameters after compilation. All colors are linear-light RGB.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledMaterial {
    pub texture: Option<Arc<Texture>>,
    /// Used when `texture` is `None` (or to modulate it).
    pub base_color: [f32; 3],
    pub emissive: [f32; 3],
    pub emissive_strength: f32,
    /// When true (no explicit `emissive` colour), the emission is multiplied
    /// by the sampled surface colour (used for the Sun); otherwise `emissive`
    /// is an absolute linear-light glow colour.
    pub emissive_modulated: bool,
    /// 0 = smooth/mirror-like, 1 = matte.
    pub roughness: f32,
    pub specular: f32,
    pub opacity: f32,
    pub atmosphere: [f32; 3],
    pub atmosphere_strength: f32,
    pub double_sided: bool,
    pub transparent: bool,
}

impl Default for CompiledMaterial {
    fn default() -> Self {
        Self {
            texture: None,
            base_color: [0.55, 0.62, 0.75],
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 0.0,
            emissive_modulated: false,
            roughness: 0.65,
            specular: 0.25,
            opacity: 1.0,
            atmosphere: [0.0, 0.0, 0.0],
            atmosphere_strength: 0.0,
            double_sided: false,
            transparent: false,
        }
    }
}

/// Immutable CPU mesh: local-space geometry plus its compiled material.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material: CompiledMaterial,
}

impl CompiledMesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LightKind {
    #[default]
    Ambient,
    Directional,
    Point,
}

impl LightKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ambient" | "fill" => Ok(Self::Ambient),
            "directional" | "sun" | "infinite" => Ok(Self::Directional),
            "point" | "omni" | "lamp" => Ok(Self::Point),
            other => Err(format!(
                "unsupported light kind '{other}'; expected ambient, directional, or point"
            )),
        }
    }
}

/// Compiled light parameters (linear-light RGB, world-independent).
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledLight {
    pub kind: LightKind,
    pub color: [f32; 3],
    pub intensity: f32,
    /// Point-light attenuation distance; 0 disables distance falloff.
    pub range: f32,
    /// Travel direction for directional lights.
    pub direction: [f32; 3],
}

/// Runtime evaluated 3D transform for a mesh or light.
#[derive(Debug, Clone, Copy)]
pub struct Transform3 {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Transform3 {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

/// sRGB (0..1) → linear-light (0..1).
#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear-light (0..1) → sRGB (0..1).
#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Convert an sRGB u8 channel into linear light.
#[inline]
pub fn u8_to_linear(c: u8) -> f32 {
    srgb_to_linear(c as f32 / 255.0)
}
