//! Procedural 3D primitives and inline mesh triangulation.
//!
//! Meshes are compiled into indexed triangle lists in local space with
//! analytic/derived normals and UVs. No third-party asset loader is required
//! for Phase 1 primitives; glTF/OBJ import can layer on the same
//! [`MeshGeometry`] representation later.

use glam::Vec3;

/// Indexed triangle geometry in local 3D space (right-handed, +Y up).
#[derive(Debug, Clone, Default)]
pub struct MeshGeometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// Geometry parameters collected from `objects[].mesh`.
#[derive(Debug, Clone)]
pub struct PrimitiveParams {
    pub radius: Option<f64>,
    pub inner_radius: Option<f64>,
    pub outer_radius: Option<f64>,
    pub tube_radius: Option<f64>,
    pub size: Option<[f64; 3]>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub depth: Option<f64>,
    pub segments: Option<u32>,
    pub rings: Option<u32>,
}

impl Default for PrimitiveParams {
    fn default() -> Self {
        Self {
            radius: None,
            inner_radius: None,
            outer_radius: None,
            tube_radius: None,
            size: None,
            width: None,
            height: None,
            depth: None,
            segments: None,
            rings: None,
        }
    }
}

#[inline]
fn as_f32(v: f64) -> f32 {
    v as f32
}

/// Build one of the built-in procedural primitives.
pub fn build_primitive(name: &str, p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    match name.trim().to_ascii_lowercase().as_str() {
        "sphere" | "uv_sphere" | "ball" | "globe" => build_sphere(p),
        "box" | "cube" => build_box(p),
        "plane" | "quad" => build_plane(p),
        "torus" | "donut" => build_torus(p),
        "ring" | "annulus" | "orbit" => build_ring(p),
        "cylinder" | "tube" => build_cylinder(p),
        "cone" => build_cone(p),
        "disc" | "disk" => build_disc(p),
        other => Err(format!(
            "unsupported mesh primitive '{other}'; expected sphere, box, plane, torus, ring, cylinder, cone, or disc"
        )),
    }
}

fn build_sphere(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let r = p.radius.unwrap_or(1.0);
    if !r.is_finite() || r <= 0.0 {
        return Err("sphere requires a positive `radius`".to_string());
    }
    let segments = p.segments.unwrap_or(48).clamp(3, 256) as usize;
    let rings = p.rings.unwrap_or(24).clamp(2, 128) as usize;
    let r = as_f32(r);
    let mut g = MeshGeometry::default();
    for iy in 0..=rings {
        let v = iy as f32 / rings as f32;
        let theta = v * std::f32::consts::PI;
        let (st, ct) = theta.sin_cos();
        for ix in 0..=segments {
            let u = ix as f32 / segments as f32;
            let phi = u * std::f32::consts::TAU;
            let (sp, cp) = phi.sin_cos();
            let n = Vec3::new(st * cp, ct, st * sp);
            g.positions.push([n.x * r, n.y * r, n.z * r]);
            g.normals.push([n.x, n.y, n.z]);
            g.uvs.push([u, v]);
        }
    }
    let row = segments + 1;
    for iy in 0..rings {
        for ix in 0..segments {
            let a = (iy * row + ix) as u32;
            let b = a + 1;
            let c = a + row as u32;
            let d = c + 1;
            // Skip degenerate pole triangles.
            if iy > 0 {
                g.indices.extend_from_slice(&[a, c, b]);
            }
            if iy < rings - 1 {
                g.indices.extend_from_slice(&[b, c, d]);
            }
        }
    }
    Ok(g)
}

fn build_box(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let [w, h, d] = p.size.unwrap_or([
        p.width.unwrap_or(1.0),
        p.height.unwrap_or(1.0),
        p.depth.unwrap_or(1.0),
    ]);
    if !(w.is_finite() && h.is_finite() && d.is_finite()) || w <= 0.0 || h <= 0.0 || d <= 0.0 {
        return Err("box requires positive `size: [w, h, d]` values".to_string());
    }
    let (hx, hy, hz) = ((w / 2.0) as f32, (h / 2.0) as f32, (d / 2.0) as f32);
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        (
            [0.0, 0.0, 1.0],
            [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [hx, -hy, -hz],
                [-hx, -hy, -hz],
                [-hx, hy, -hz],
                [hx, hy, -hz],
            ],
        ),
        (
            [1.0, 0.0, 0.0],
            [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-hx, -hy, -hz],
                [-hx, -hy, hz],
                [-hx, hy, hz],
                [-hx, hy, -hz],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [hx, -hy, hz],
                [-hx, -hy, hz],
            ],
        ),
    ];
    let mut g = MeshGeometry::default();
    for (normal, corners) in faces {
        let base = g.positions.len() as u32;
        for (i, c) in corners.iter().enumerate() {
            g.positions.push(*c);
            g.normals.push(normal);
            g.uvs.push(match i {
                0 => [0.0, 1.0],
                1 => [1.0, 1.0],
                2 => [1.0, 0.0],
                _ => [0.0, 0.0],
            });
        }
        g.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Ok(g)
}

fn build_plane(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let (w, h) = match p.size {
        Some([w, h, _]) => (w, h),
        _ => (p.width.unwrap_or(1.0), p.height.unwrap_or(1.0)),
    };
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
        return Err("plane requires positive width/height".to_string());
    }
    let (hx, hy) = ((w / 2.0) as f32, (h / 2.0) as f32);
    Ok(MeshGeometry {
        positions: vec![
            [-hx, -hy, 0.0],
            [hx, -hy, 0.0],
            [hx, hy, 0.0],
            [-hx, hy, 0.0],
        ],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        uvs: vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
        indices: vec![0, 1, 2, 0, 2, 3],
    })
}

fn build_torus(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let major = if let Some(r) = p.radius {
        r
    } else if let (Some(outer), Some(inner)) = (p.outer_radius, p.inner_radius) {
        (outer + inner) / 2.0
    } else {
        1.0
    };
    let tube = p.tube_radius.unwrap_or_else(|| {
        if let (Some(outer), Some(inner)) = (p.outer_radius, p.inner_radius) {
            (outer - inner).abs() / 2.0
        } else {
            major * 0.15
        }
    });
    if !major.is_finite() || major <= 0.0 || !tube.is_finite() || tube <= 0.0 {
        return Err("torus requires positive major and tube radii".to_string());
    }
    let segments = p.segments.unwrap_or(48).clamp(3, 256) as usize;
    let rings = p.rings.unwrap_or(24).clamp(3, 256) as usize;
    let (major, tube) = (major as f32, tube as f32);
    let mut g = MeshGeometry::default();
    for i in 0..=rings {
        let v = i as f32 / rings as f32;
        let theta = v * std::f32::consts::TAU;
        let (st, ct) = theta.sin_cos();
        for j in 0..=segments {
            let u = j as f32 / segments as f32;
            let phi = u * std::f32::consts::TAU;
            let (sp, cp) = phi.sin_cos();
            let r = major + tube * ct;
            let pos = Vec3::new(r * cp, tube * st, r * sp);
            let normal = Vec3::new(ct * cp, st, ct * sp);
            g.positions.push([pos.x, pos.y, pos.z]);
            g.normals.push([normal.x, normal.y, normal.z]);
            g.uvs.push([u, v]);
        }
    }
    let row = segments + 1;
    for i in 0..rings {
        for j in 0..segments {
            let a = (i * row + j) as u32;
            let b = a + 1;
            let c = a + row as u32;
            let d = c + 1;
            g.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    Ok(g)
}

fn build_ring(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let outer = p
        .outer_radius
        .or(p.radius)
        .ok_or_else(|| "ring requires `outer_radius` (or `radius`)".to_string())?;
    let inner = p.inner_radius.unwrap_or(outer * 0.7);
    if !outer.is_finite() || !inner.is_finite() || inner < 0.0 || outer <= inner {
        return Err("ring requires 0 <= inner_radius < outer_radius".to_string());
    }
    let segments = p.segments.unwrap_or(128).clamp(8, 512) as usize;
    let (inner, outer) = (inner as f32, outer as f32);
    let mut g = MeshGeometry::default();
    for j in 0..=segments {
        let ang = j as f32 / segments as f32 * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        for (k, r) in [inner, outer].iter().enumerate() {
            g.positions.push([r * c, 0.0, r * s]);
            g.normals.push([0.0, 1.0, 0.0]);
            g.uvs.push([k as f32, j as f32 / segments as f32]);
        }
    }
    for j in 0..segments {
        let a = (j * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        g.indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
    Ok(g)
}

fn build_cylinder(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let r = p.radius.unwrap_or(1.0);
    let h = p.height.or_else(|| p.size.map(|s| s[1])).unwrap_or(1.0);
    if !r.is_finite() || r <= 0.0 || !h.is_finite() || h <= 0.0 {
        return Err("cylinder requires positive radius and height".to_string());
    }
    let segments = p.segments.unwrap_or(48).clamp(3, 256) as usize;
    let (r, hy) = (r as f32, (h / 2.0) as f32);
    let mut g = MeshGeometry::default();
    // Side wall.
    for iy in 0..=1 {
        let y = if iy == 0 { -hy } else { hy };
        let v = 1.0 - iy as f32;
        for ix in 0..=segments {
            let u = ix as f32 / segments as f32;
            let ang = u * std::f32::consts::TAU;
            let (s, c) = ang.sin_cos();
            g.positions.push([r * c, y, r * s]);
            g.normals.push([c, 0.0, s]);
            g.uvs.push([u, v]);
        }
    }
    let row = segments + 1;
    for ix in 0..segments {
        let a = ix as u32;
        let b = a + 1;
        let c = a + row as u32;
        let d = c + 1;
        g.indices.extend_from_slice(&[a, b, c, b, d, c]);
    }
    // Caps (separate vertices for flat normals).
    for (y, ny) in [(-hy, -1.0f32), (hy, 1.0f32)] {
        let center = g.positions.len() as u32;
        g.positions.push([0.0, y, 0.0]);
        g.normals.push([0.0, ny, 0.0]);
        g.uvs.push([0.5, 0.5]);
        for ix in 0..=segments {
            let ang = ix as f32 / segments as f32 * std::f32::consts::TAU;
            let (s, c) = ang.sin_cos();
            g.positions.push([r * c, y, r * s]);
            g.normals.push([0.0, ny, 0.0]);
            g.uvs.push([0.5 + 0.5 * c, 0.5 + 0.5 * s]);
        }
        for ix in 0..segments {
            let p0 = center + 1 + ix as u32;
            let p1 = p0 + 1;
            if ny > 0.0 {
                g.indices.extend_from_slice(&[center, p0, p1]);
            } else {
                g.indices.extend_from_slice(&[center, p1, p0]);
            }
        }
    }
    Ok(g)
}

fn build_cone(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let r = p.radius.unwrap_or(1.0);
    let h = p.height.or_else(|| p.size.map(|s| s[1])).unwrap_or(1.0);
    if !r.is_finite() || r <= 0.0 || !h.is_finite() || h <= 0.0 {
        return Err("cone requires positive radius and height".to_string());
    }
    let segments = p.segments.unwrap_or(48).clamp(3, 256) as usize;
    let (r, hy) = (r as f32, (h / 2.0) as f32);
    let mut g = MeshGeometry::default();
    let slope = (r / (2.0 * hy)).atan();
    let ny = slope.sin();
    let nr = slope.cos();
    for ix in 0..=segments {
        let u = ix as f32 / segments as f32;
        let ang = u * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        g.positions.push([r * c, -hy, r * s]);
        g.normals.push([nr * c, ny, nr * s]);
        g.uvs.push([u, 1.0]);
        g.positions.push([0.0, hy, 0.0]);
        g.normals.push([nr * c, ny, nr * s]);
        g.uvs.push([u, 0.0]);
    }
    for ix in 0..segments {
        let a = (ix * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        g.indices.extend_from_slice(&[a, b, c, c, b, d]);
    }
    // Base cap.
    let center = g.positions.len() as u32;
    g.positions.push([0.0, -hy, 0.0]);
    g.normals.push([0.0, -1.0, 0.0]);
    g.uvs.push([0.5, 0.5]);
    for ix in 0..=segments {
        let ang = ix as f32 / segments as f32 * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        g.positions.push([r * c, -hy, r * s]);
        g.normals.push([0.0, -1.0, 0.0]);
        g.uvs.push([0.5 + 0.5 * c, 0.5 + 0.5 * s]);
    }
    for ix in 0..segments {
        let p0 = center + 1 + ix as u32;
        let p1 = p0 + 1;
        g.indices.extend_from_slice(&[center, p1, p0]);
    }
    Ok(g)
}

fn build_disc(p: &PrimitiveParams) -> Result<MeshGeometry, String> {
    let r = p.radius.unwrap_or(1.0);
    if !r.is_finite() || r <= 0.0 {
        return Err("disc requires a positive radius".to_string());
    }
    let segments = p.segments.unwrap_or(64).clamp(3, 256) as usize;
    let r = r as f32;
    let mut g = MeshGeometry::default();
    g.positions.push([0.0, 0.0, 0.0]);
    g.normals.push([0.0, 0.0, 1.0]);
    g.uvs.push([0.5, 0.5]);
    for ix in 0..=segments {
        let ang = ix as f32 / segments as f32 * std::f32::consts::TAU;
        let (s, c) = ang.sin_cos();
        g.positions.push([r * c, r * s, 0.0]);
        g.normals.push([0.0, 0.0, 1.0]);
        g.uvs.push([0.5 + 0.5 * c, 0.5 + 0.5 * s]);
    }
    for ix in 0..segments {
        g.indices
            .extend_from_slice(&[0, (ix + 1) as u32, (ix + 2) as u32]);
    }
    Ok(g)
}

/// Compile an inline arbitrary mesh. Faces are triangulated as fans; normals
/// are smooth (area-weighted average) unless `flat` is true.
pub fn build_inline(
    vertices: &[[f64; 3]],
    faces: &[Vec<usize>],
    uvs: &[[f64; 2]],
    flat: bool,
) -> Result<MeshGeometry, String> {
    if vertices.len() < 3 {
        return Err("inline mesh requires at least 3 `vertices`".to_string());
    }
    if faces.is_empty() {
        return Err("inline mesh requires non-empty `faces`".to_string());
    }
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for (fi, face) in faces.iter().enumerate() {
        if face.len() < 3 {
            return Err(format!("inline mesh face {fi} has fewer than 3 indices"));
        }
        for &idx in face {
            if idx >= vertices.len() {
                return Err(format!(
                    "inline mesh face {fi} references vertex {idx} but only {} vertices exist",
                    vertices.len()
                ));
            }
        }
        for k in 1..face.len() - 1 {
            tris.push([face[0], face[k], face[k + 1]]);
        }
    }
    if tris.is_empty() {
        return Err("inline mesh produced no triangles".to_string());
    }
    let pos_f: Vec<Vec3> = vertices
        .iter()
        .map(|v| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32))
        .collect();
    // Area-weighted smooth vertex normals.
    let mut accum = vec![Vec3::ZERO; pos_f.len()];
    for t in &tris {
        let a = pos_f[t[0]];
        let b = pos_f[t[1]];
        let c = pos_f[t[2]];
        let n = (b - a).cross(c - a);
        accum[t[0]] += n;
        accum[t[1]] += n;
        accum[t[2]] += n;
    }
    let smooth_normals: Vec<Vec3> = accum
        .into_iter()
        .map(|n| {
            if n.length_squared() > 1e-12 {
                n.normalize()
            } else {
                Vec3::Y
            }
        })
        .collect();
    let uv_for = |i: usize| -> [f32; 2] {
        uvs.get(i)
            .map(|uv| [uv[0] as f32, uv[1] as f32])
            .unwrap_or([0.0, 0.0])
    };
    let mut g = MeshGeometry::default();
    for t in &tris {
        let a = pos_f[t[0]];
        let b = pos_f[t[1]];
        let c = pos_f[t[2]];
        let face_n = (b - a).cross(c - a);
        let face_n = if face_n.length_squared() > 1e-12 {
            face_n.normalize()
        } else {
            Vec3::Y
        };
        for &vi in t {
            let p = pos_f[vi];
            g.positions.push([p.x, p.y, p.z]);
            let n = if flat { face_n } else { smooth_normals[vi] };
            g.normals.push([n.x, n.y, n.z]);
            // If no UVs were authored, fall back to spherical coordinates so
            // procedural textures still wrap sensibly.
            let uv = if uvs.is_empty() {
                let d = if p.length_squared() > 1e-12 {
                    p.normalize()
                } else {
                    Vec3::Z
                };
                let u = d.z.atan2(d.x) / std::f32::consts::TAU + 0.5;
                let v = d.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
                [u, v]
            } else {
                uv_for(vi)
            };
            g.uvs.push(uv);
        }
        let base = g.positions.len() as u32 - 3;
        g.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    Ok(g)
}
