//! Compile-time helpers that turn parsed MotionScript 3D AST blocks into the
//! immutable scene data consumed by the native renderer.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::lang::ast::{LightAst, MaterialAst, MeshAst};
use crate::lang::units::RgbaColor;

use super::mesh::{build_inline, build_primitive, MeshGeometry, PrimitiveParams};
use super::texture::{generate_texture, TextureSpec};
use super::types::{
    srgb_to_linear, CompiledLight, CompiledMaterial, CompiledMesh, LightKind, SkyKind, Texture,
};

/// Resolve a `$palette` token or CSS colour into linear-light RGB.
pub fn resolve_linear_color(
    value: &str,
    palette: &BTreeMap<String, RgbaColor>,
    what: &str,
) -> Result<[f32; 3], String> {
    let trimmed = value.trim();
    let rgba = if let Some(tok) = trimmed.strip_prefix('$') {
        palette
            .get(tok)
            .copied()
            .ok_or_else(|| format!("unknown palette color '${tok}' for {what}"))?
    } else {
        RgbaColor::parse(trimmed).map_err(|e| format!("invalid {what} color '{value}': {e}"))?
    };
    Ok([
        srgb_to_linear(rgba.r as f32 / 255.0),
        srgb_to_linear(rgba.g as f32 / 255.0),
        srgb_to_linear(rgba.b as f32 / 255.0),
    ])
}

fn rgba_to_linear(c: RgbaColor) -> [f32; 3] {
    [
        srgb_to_linear(c.r as f32 / 255.0),
        srgb_to_linear(c.g as f32 / 255.0),
        srgb_to_linear(c.b as f32 / 255.0),
    ]
}

fn scale_rgb(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Compile a `mesh:` block into indexed geometry + material + baked texture.
pub fn compile_mesh(
    ast: &MeshAst,
    fallback_fill: Option<RgbaColor>,
    palette: &BTreeMap<String, RgbaColor>,
) -> Result<CompiledMesh, String> {
    let params = PrimitiveParams {
        radius: ast.radius,
        inner_radius: ast.inner_radius,
        outer_radius: ast.outer_radius,
        tube_radius: ast.tube_radius,
        size: ast.size,
        width: ast.width,
        height: ast.height,
        depth: ast.depth,
        segments: ast.segments,
        rings: ast.rings,
    };
    let geometry: MeshGeometry = if let Some(prim) = &ast.primitive {
        build_primitive(prim, &params)?
    } else if !ast.vertices.is_empty() || !ast.faces.is_empty() {
        build_inline(
            &ast.vertices,
            &ast.faces,
            &ast.uvs,
            ast.flat_shading.unwrap_or(true),
        )?
    } else {
        return Err(
            "mesh object requires `mesh.primitive` (sphere, box, plane, torus, ring, cylinder, cone, disc) or inline `mesh.vertices` + `mesh.faces`"
                .to_string(),
        );
    };
    if geometry.indices.is_empty() {
        return Err("mesh produced no triangles".to_string());
    }
    let fallback = fallback_fill.map(rgba_to_linear);
    let material = compile_material(ast.material.as_ref(), fallback, palette)?;
    Ok(CompiledMesh {
        positions: geometry.positions,
        normals: geometry.normals,
        uvs: geometry.uvs,
        indices: geometry.indices,
        material,
    })
}

fn compile_material(
    ast: Option<&MaterialAst>,
    fallback: Option<[f32; 3]>,
    palette: &BTreeMap<String, RgbaColor>,
) -> Result<CompiledMaterial, String> {
    let default_ast = MaterialAst::default();
    let ast = ast.unwrap_or(&default_ast);
    let pattern_raw = ast
        .pattern
        .as_deref()
        .map(|p| p.trim().to_ascii_lowercase())
        .unwrap_or_else(|| {
            if ast.color2.is_some() {
                "noise".to_string()
            } else {
                "solid".to_string()
            }
        });
    let pattern = match pattern_raw.as_str() {
        "gas_giant" | "jupiter" | "saturn" => "bands".to_string(),
        "mercury" => "rock".to_string(),
        "star" => "sun".to_string(),
        "clouds" | "marble" => "noise".to_string(),
        other => other.to_string(),
    };

    // Per-pattern default palettes; `color` falls back to the 2D style fill or
    // a neutral gray-blue so a bare mesh is still visible.
    let (default_c1, default_c2, default_c3) = match pattern.as_str() {
        "earth" => (
            [0.004, 0.025, 0.11],
            [0.025, 0.16, 0.045],
            [0.82, 0.88, 0.92],
        ),
        "mars" => (
            [0.38, 0.085, 0.035],
            [0.12, 0.035, 0.02],
            [0.85, 0.83, 0.78],
        ),
        "rock" => ([0.32, 0.31, 0.29], [0.085, 0.08, 0.075], [0.62, 0.59, 0.52]),
        "sun" => ([1.0, 0.56, 0.13], [0.95, 0.18, 0.012], [1.0, 0.87, 0.5]),
        "bands" => ([0.62, 0.42, 0.22], [0.28, 0.17, 0.1], [0.82, 0.68, 0.45]),
        "rings" => ([0.62, 0.52, 0.36], [0.4, 0.33, 0.22], [0.9, 0.82, 0.62]),
        _ => (
            fallback.unwrap_or([0.24, 0.32, 0.46]),
            [0.06, 0.08, 0.12],
            [0.72, 0.78, 0.88],
        ),
    };
    let c1 = match &ast.color {
        Some(c) => resolve_linear_color(c, palette, "material.color")?,
        None => fallback.unwrap_or(default_c1),
    };
    let c2 = match &ast.color2 {
        Some(c) => resolve_linear_color(c, palette, "material.color2")?,
        None => {
            if ast.color.is_some() && pattern != "earth" && pattern != "mars" && pattern != "rock" {
                scale_rgb(c1, 0.55)
            } else {
                default_c2
            }
        }
    };
    let c3 = match &ast.color3 {
        Some(c) => resolve_linear_color(c, palette, "material.color3")?,
        None => default_c3,
    };
    let spot_color = match &ast.spot_color {
        Some(c) => resolve_linear_color(c, palette, "material.spot_color")?,
        None => [0.5, 0.09, 0.03],
    };

    let seed = ast.seed.unwrap_or(1.0);
    if !seed.is_finite() {
        return Err("material.seed must be finite".to_string());
    }
    let scale = ast.scale.unwrap_or(1.0);
    if !scale.is_finite() || scale <= 0.0 {
        return Err("material.scale must be a positive finite number".to_string());
    }
    let roughness = ast.roughness.unwrap_or(0.62);
    let specular = ast.specular.unwrap_or_else(|| {
        if pattern == "earth" {
            0.5
        } else if pattern == "sun" {
            0.0
        } else {
            0.25
        }
    });
    if !(0.0..=1.0).contains(&roughness) {
        return Err("material.roughness must be between 0 and 1".to_string());
    }
    if !(0.0..=1.0).contains(&specular) {
        return Err("material.specular must be between 0 and 1".to_string());
    }
    let opacity = ast.opacity.unwrap_or(1.0);
    if !(0.0..=1.0).contains(&opacity) {
        return Err("material.opacity must be between 0 and 1".to_string());
    }
    let emissive_strength =
        ast.emissive_strength
            .unwrap_or_else(|| if pattern == "sun" { 1.6 } else { 0.0 });
    if !emissive_strength.is_finite() || emissive_strength < 0.0 {
        return Err("material.emissive_strength must be a non-negative finite number".to_string());
    }
    let (emissive, emissive_modulated) = match &ast.emissive {
        Some(c) => (
            resolve_linear_color(c, palette, "material.emissive")?,
            false,
        ),
        None => ([1.0, 1.0, 1.0], true),
    };
    let atmosphere = match &ast.atmosphere {
        Some(c) => resolve_linear_color(c, palette, "material.atmosphere")?,
        None => [0.0, 0.0, 0.0],
    };
    let atmosphere_strength = ast.atmosphere_strength.unwrap_or(0.0).max(0.0);
    let double_sided = ast.double_sided.unwrap_or(pattern == "rings");
    let transparent = opacity < 1.0 || pattern == "rings";

    let has_texture = pattern != "solid" || ast.color2.is_some() || ast.color3.is_some();
    let texture: Option<Arc<Texture>> = if has_texture {
        let (default_w, default_h) = if pattern == "rings" {
            (768, 4)
        } else {
            (512, 256)
        };
        let spec = TextureSpec {
            pattern: pattern.clone(),
            color: c1,
            color2: c2,
            color3: c3,
            spot_color,
            spot_lat: ast.spot_lat.unwrap_or(-22.0) as f32,
            spot_lon: ast.spot_lon.unwrap_or(210.0) as f32,
            spot_radius: ast.spot_radius.unwrap_or(0.0) as f32,
            scale: scale as f32,
            bands: ast.bands.unwrap_or(9.0) as f32,
            turbulence: ast.turbulence.unwrap_or(0.6) as f32,
            seed: seed.abs() as u32,
            width: ast.texture_width.unwrap_or(default_w),
            height: ast.texture_height.unwrap_or(default_h),
        };
        Some(Arc::new(generate_texture(&spec)))
    } else {
        None
    };

    Ok(CompiledMaterial {
        texture,
        base_color: c1,
        emissive,
        emissive_strength: emissive_strength as f32,
        emissive_modulated,
        roughness: roughness as f32,
        specular: specular as f32,
        opacity: opacity as f32,
        atmosphere,
        atmosphere_strength: atmosphere_strength as f32,
        double_sided,
        transparent,
    })
}

/// Compile a `light:` block into renderer light parameters.
pub fn compile_light(
    ast: &LightAst,
    palette: &BTreeMap<String, RgbaColor>,
) -> Result<CompiledLight, String> {
    let kind = match &ast.kind {
        Some(k) => LightKind::parse(k)?,
        None => LightKind::Point,
    };
    let color = match &ast.color {
        Some(c) => resolve_linear_color(c, palette, "light.color")?,
        None => [1.0, 1.0, 1.0],
    };
    let intensity = ast.intensity.unwrap_or(1.0);
    if !intensity.is_finite() || intensity < 0.0 {
        return Err("light.intensity must be a non-negative finite number".to_string());
    }
    let range = ast.range.unwrap_or(0.0);
    if !range.is_finite() || range < 0.0 {
        return Err("light.range must be a non-negative finite number".to_string());
    }
    let dir = ast.direction.unwrap_or([0.0, -1.0, 0.0]);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if !len.is_finite() || len <= 1e-9 {
        return Err("light.direction must be a non-zero vector".to_string());
    }
    Ok(CompiledLight {
        kind,
        color,
        intensity: intensity as f32,
        range: range as f32,
        direction: [
            (dir[0] / len) as f32,
            (dir[1] / len) as f32,
            (dir[2] / len) as f32,
        ],
    })
}

/// Parse sky + post settings from a camera AST (called by the compiler).
pub fn parse_sky(s: &str) -> Result<SkyKind, String> {
    SkyKind::parse(s)
}
