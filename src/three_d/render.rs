//! Native CPU 3D renderer: perspective camera, near-plane clipping, z-buffered
//! triangle rasterizer, procedural sky, PBR-lite shading, bloom and filmic tone
//! mapping. Everything is deterministic and runs without a GPU or browser.
//!
//! Pipeline per frame:
//! 1. Evaluate lights + camera matrices.
//! 2. Fill the internal linear-light color buffer with background/sky.
//! 3. Rasterize opaque meshes with a depth buffer.
//! 4. Rasterize transparent meshes (rings) back-to-front with depth testing.
//! 5. Downsample SSAA, add bloom, tone map and encode sRGB.

use glam::camera::rh::{proj::opengl as proj_gl, view::look_at_mat4};
use glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use image::{Rgba, RgbaImage};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};
use rayon::prelude::*;

use crate::lang::units::RgbaColor;

use super::types::{
    linear_to_srgb, CompiledLight, CompiledMaterial, CompiledMesh, LightKind, SkyKind, Transform3,
};

/// Evaluated 3D camera for one frame.
#[derive(Debug, Clone)]
pub struct SceneCamera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub fov_deg: f32,
    pub near: f32,
    pub far: f32,
    pub sky: SkyKind,
    pub sky_density: f32,
    pub sky_seed: u32,
    pub sky_nebula: f32,
    pub bloom: f32,
    pub bloom_threshold: f32,
    pub bloom_radius: f32,
    pub exposure: f32,
    pub ssaa: u32,
}

impl Default for SceneCamera {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 1000.0],
            target: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 45.0,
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

/// One evaluated mesh instance for the 3D pass.
pub struct MeshInstance<'a> {
    pub mesh: &'a CompiledMesh,
    pub transform: Transform3,
    pub opacity: f32,
}

/// One evaluated light instance for the 3D pass.
pub struct LightInstance<'a> {
    pub light: &'a CompiledLight,
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

#[derive(Debug, Clone, Copy)]
struct ResolvedLight {
    kind: LightKind,
    color: Vec3,
    intensity: f32,
    range: f32,
    position: Vec3,
    /// Unit vector pointing from the light toward the scene.
    direction: Vec3,
}

/// A triangle vertex after near-plane clipping in view space.
#[derive(Debug, Clone, Copy)]
struct ViewVertex {
    view: Vec3,
    world: Vec3,
    normal: Vec3,
    uv: Vec2,
}

/// A projected triangle ready for rasterization.
#[derive(Debug, Clone, Copy)]
struct ScreenVertex {
    x: f32,
    y: f32,
    depth: f32,
    inv_depth: f32,
    world: Vec3,
    normal: Vec3,
    uv: Vec2,
}

#[derive(Debug, Clone, Copy)]
struct ScreenTri {
    v: [ScreenVertex; 3],
    /// View-space centroid depth (for transparent sorting).
    centroid_depth: f32,
}

struct PreparedMesh<'a> {
    mesh: &'a CompiledMesh,
    view_positions: Vec<Vec3>,
    world_positions: Vec<Vec3>,
    world_normals: Vec<Vec3>,
    opacity: f32,
}

/// Render a complete native 3D scene into an RGBA image.
///
/// `background` is the composition background (used when no sky is active and
/// as the opaque fallback alpha for sky-less passes). For transparent timeline
/// clip targets pass `[0, 0, 0, 0]`.
pub fn render_scene(
    width: u32,
    height: u32,
    meshes: &[MeshInstance<'_>],
    lights: &[LightInstance<'_>],
    camera: &SceneCamera,
    background: RgbaColor,
) -> RgbaImage {
    let width = width.max(1);
    let height = height.max(1);
    let ssaa = camera.ssaa.clamp(1, 3) as u32;
    let rw = width * ssaa;
    let rh = height * ssaa;

    // Camera matrices.
    let target = Vec3::from_array(camera.target);
    let mut position = Vec3::from_array(camera.position);
    let rot_q = {
        let rx = camera.rotation_deg[0].to_radians();
        let ry = camera.rotation_deg[1].to_radians();
        let rz = camera.rotation_deg[2].to_radians();
        // X/Y rotation orbits the eye around the target; Z is a camera roll.
        Quat::from_euler(EulerRot::XYZ, rx, ry, 0.0) * Quat::from_euler(EulerRot::ZYX, 0.0, 0.0, rz)
    };
    if rot_q != Quat::IDENTITY {
        position = target + rot_q * (position - target);
    }
    let mut forward = (target - position).normalize_or_zero();
    if forward.length_squared() < 1e-8 {
        forward = Vec3::new(0.0, 0.0, -1.0);
        position = target - forward * 1000.0;
    }
    // Apply roll as a rotation of the up vector around forward.
    let roll = camera.rotation_deg[2].to_radians();
    let mut up = Vec3::Y;
    if roll.abs() > 1e-6 {
        up = up - forward * up.dot(forward);
        if up.length_squared() < 1e-6 {
            up = Vec3::Z;
        }
        up = up.normalize();
        up = up * roll.cos() + forward.cross(up) * roll.sin();
    }
    let aspect = rw as f32 / rh as f32;
    let fov = camera.fov_deg.clamp(1.0, 179.0).to_radians();
    let near = camera.near.max(0.001);
    let far = camera.far.max(near + 1.0);
    let view = look_at_mat4(position, target, up);
    let proj = proj_gl::perspective(fov, aspect, near, far);

    // Camera ray basis for sky generation.
    let cam_fwd = forward;
    let cam_right = cam_fwd.cross(Vec3::Y);
    let cam_right = if cam_right.length_squared() < 1e-6 {
        Vec3::X
    } else {
        cam_right.normalize()
    };
    let cam_up = cam_right.cross(cam_fwd).normalize();
    let tan_half = (fov * 0.5).tan();

    // Resolve lights. If none exist, add a neutral camera-attached headlight.
    let mut resolved_lights: Vec<ResolvedLight> = lights
        .iter()
        .map(|l| ResolvedLight {
            kind: l.light.kind,
            color: Vec3::from_array(l.light.color),
            intensity: l.light.intensity,
            range: l.light.range,
            position: Vec3::from_array(l.position),
            direction: Vec3::from_array(l.direction).normalize_or_zero(),
        })
        .collect();
    if resolved_lights.is_empty() {
        resolved_lights.push(ResolvedLight {
            kind: LightKind::Directional,
            color: Vec3::new(1.0, 0.98, 0.95),
            intensity: 1.15,
            range: 0.0,
            position: Vec3::ZERO,
            direction: cam_fwd,
        });
        resolved_lights.push(ResolvedLight {
            kind: LightKind::Ambient,
            color: Vec3::new(0.55, 0.65, 0.85),
            intensity: 0.25,
            range: 0.0,
            position: Vec3::ZERO,
            direction: Vec3::ZERO,
        });
    }

    // Prepare mesh instances in world/view space.
    let prepared: Vec<PreparedMesh<'_>> = meshes
        .iter()
        .filter_map(|inst| {
            if inst.mesh.indices.is_empty() || inst.mesh.positions.is_empty() {
                return None;
            }
            let t = inst.transform;
            let rot = EulerRot::XYZ;
            let model = Mat4::from_translation(Vec3::from_array(t.position))
                * Mat4::from_euler(
                    rot,
                    t.rotation_deg[0].to_radians(),
                    t.rotation_deg[1].to_radians(),
                    t.rotation_deg[2].to_radians(),
                )
                * Mat4::from_scale(Vec3::from_array(t.scale));
            let normal_mat = Mat3::from_mat4(model).inverse().transpose();
            let n = inst.mesh.positions.len();
            let mut world_positions = Vec::with_capacity(n);
            let mut view_positions = Vec::with_capacity(n);
            let mut world_normals = Vec::with_capacity(n);
            for i in 0..n {
                let p = Vec3::from_array(inst.mesh.positions[i]);
                let world = model.transform_point3(p);
                world_positions.push(world);
                view_positions.push(view.transform_point3(world));
                let nrm = if i < inst.mesh.normals.len() {
                    Vec3::from_array(inst.mesh.normals[i])
                } else {
                    Vec3::Y
                };
                world_normals.push((normal_mat * nrm).normalize_or_zero());
            }
            Some(PreparedMesh {
                mesh: inst.mesh,
                view_positions,
                world_positions,
                world_normals,
                opacity: inst.opacity,
            })
        })
        .collect();

    // Linear color + alpha + depth buffers.
    let pixel_count = (rw * rh) as usize;
    let bg_linear = Vec3::new(
        crate::three_d::types::srgb_to_linear(background.r as f32 / 255.0),
        crate::three_d::types::srgb_to_linear(background.g as f32 / 255.0),
        crate::three_d::types::srgb_to_linear(background.b as f32 / 255.0),
    );
    let bg_alpha = background.a as f32 / 255.0;
    let sky = camera.sky;
    let sky_density = camera.sky_density.max(0.0);
    let sky_nebula = camera.sky_nebula;
    let sky_seed = camera.sky_seed;
    let nebula_fbm: Option<Fbm<Perlin>> = if sky == SkyKind::Space && sky_nebula > 0.0 {
        Some(
            Fbm::<Perlin>::new(sky_seed.wrapping_add(7))
                .set_octaves(3)
                .set_frequency(1.35)
                .set_persistence(0.55),
        )
    } else {
        None
    };

    let mut color: Vec<[f32; 3]> = vec![[0.0; 3]; pixel_count];
    let mut alpha: Vec<f32> = vec![0.0; pixel_count];
    // Fill background / sky in parallel rows.
    color
        .par_chunks_mut(rw as usize)
        .zip(alpha.par_chunks_mut(rw as usize))
        .enumerate()
        .for_each(|(y, (row_color, row_alpha))| {
            let ndc_y = 1.0 - (y as f32 + 0.5) / rh as f32 * 2.0;
            for (x, (c, a)) in row_color.iter_mut().zip(row_alpha.iter_mut()).enumerate() {
                let ndc_x = (x as f32 + 0.5) / rw as f32 * 2.0 - 1.0;
                match sky {
                    SkyKind::None => {
                        *c = bg_linear.to_array();
                        *a = bg_alpha;
                    }
                    SkyKind::Stars | SkyKind::Space => {
                        let dir = (cam_fwd
                            + cam_right * (ndc_x * aspect * tan_half)
                            + cam_up * (ndc_y * tan_half))
                            .normalize();
                        let col = sample_sky(
                            dir,
                            sky,
                            camera.sky_seed,
                            sky_density,
                            sky_nebula,
                            bg_linear,
                            nebula_fbm.as_ref(),
                        );
                        *c = col.to_array();
                        *a = 1.0;
                    }
                }
            }
        });

    let mut zbuf: Vec<f32> = vec![f32::INFINITY; pixel_count];

    // Helper: project + clip + rasterize one prepared mesh.
    let rasterize_mesh = |prep: &PreparedMesh<'_>,
                          transparent: bool,
                          color: &mut [[f32; 3]],
                          alpha: &mut [f32],
                          zbuf: &mut Vec<f32>| {
        let mesh = prep.mesh;
        let material = &mesh.material;
        let idx = &mesh.indices;
        let tri_count = idx.len() / 3;
        let mut sorted_tris: Vec<ScreenTri> = Vec::new();
        for ti in 0..tri_count {
            let i0 = idx[ti * 3] as usize;
            let i1 = idx[ti * 3 + 1] as usize;
            let i2 = idx[ti * 3 + 2] as usize;
            if i0 >= prep.view_positions.len()
                || i1 >= prep.view_positions.len()
                || i2 >= prep.view_positions.len()
            {
                continue;
            }
            let uv = |i: usize| -> Vec2 {
                mesh.uvs
                    .get(i)
                    .map(|u| Vec2::new(u[0], u[1]))
                    .unwrap_or(Vec2::ZERO)
            };
            let vv = [
                ViewVertex {
                    view: prep.view_positions[i0],
                    world: prep.world_positions[i0],
                    normal: prep.world_normals[i0],
                    uv: uv(i0),
                },
                ViewVertex {
                    view: prep.view_positions[i1],
                    world: prep.world_positions[i1],
                    normal: prep.world_normals[i1],
                    uv: uv(i1),
                },
                ViewVertex {
                    view: prep.view_positions[i2],
                    world: prep.world_positions[i2],
                    normal: prep.world_normals[i2],
                    uv: uv(i2),
                },
            ];
            // Near-plane clip: visible when view.z <= -near.
            let plane_z = -near;
            let inside = |v: &ViewVertex| v.view.z <= plane_z;
            let in0 = inside(&vv[0]);
            let in1 = inside(&vv[1]);
            let in2 = inside(&vv[2]);
            if !in0 && !in1 && !in2 {
                continue;
            }
            let mut clipped: Vec<ViewVertex> = Vec::with_capacity(4);
            if in0 && in1 && in2 {
                clipped.extend_from_slice(&vv);
            } else {
                for e in 0..3 {
                    let a = vv[e];
                    let b = vv[(e + 1) % 3];
                    let a_in = inside(&a);
                    let b_in = inside(&b);
                    if a_in {
                        clipped.push(a);
                    }
                    if a_in != b_in {
                        let t = (plane_z - a.view.z) / (b.view.z - a.view.z);
                        clipped.push(lerp_view_vertex(&a, &b, t));
                    }
                }
            }
            if clipped.len() < 3 {
                continue;
            }
            let project = |v: &ViewVertex| -> ScreenVertex {
                let clip = proj * Vec4::new(v.view.x, v.view.y, v.view.z, 1.0);
                let inv_w = if clip.w.abs() > 1e-9 {
                    1.0 / clip.w
                } else {
                    1.0 / 1e-9
                };
                let ndc = clip.truncate() * inv_w;
                let sx = (ndc.x * 0.5 + 0.5) * rw as f32;
                let sy = (0.5 - ndc.y * 0.5) * rh as f32;
                let depth = (-v.view.z).max(1e-6);
                ScreenVertex {
                    x: sx,
                    y: sy,
                    depth,
                    inv_depth: 1.0 / depth,
                    world: v.world,
                    normal: v.normal,
                    uv: v.uv,
                }
            };
            for k in 1..clipped.len() - 1 {
                let a = project(&clipped[0]);
                let b = project(&clipped[k]);
                let c = project(&clipped[k + 1]);
                // Discard triangles outside the far plane or behind projection.
                if a.depth > far && b.depth > far && c.depth > far {
                    continue;
                }
                let tri = ScreenTri {
                    v: [a, b, c],
                    centroid_depth: (a.depth + b.depth + c.depth) / 3.0,
                };
                if transparent {
                    sorted_tris.push(tri);
                } else {
                    rasterize_triangle(
                        &tri,
                        material,
                        prep.opacity,
                        &resolved_lights,
                        &position,
                        rw,
                        rh,
                        color,
                        alpha,
                        Some(zbuf),
                        false,
                    );
                }
            }
        }
        if transparent {
            sorted_tris.sort_by(|a, b| {
                b.centroid_depth
                    .partial_cmp(&a.centroid_depth)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for tri in &sorted_tris {
                rasterize_triangle(
                    tri,
                    material,
                    prep.opacity,
                    &resolved_lights,
                    &position,
                    rw,
                    rh,
                    color,
                    alpha,
                    Some(zbuf),
                    true,
                );
            }
        }
    };

    // Opaque pass first (all meshes), then transparent back-to-front pass.
    // Parallelize across horizontal bands would need per-band z buffers;
    // instead parallelize triangle pixel work inside rasterize_triangle where
    // useful. On 2-core machines single-threaded triangle setup + per-pixel
    // shading is already fast enough for typical scenes.
    for prep in &prepared {
        if !prep.mesh.material.transparent {
            rasterize_mesh(prep, false, &mut color, &mut alpha, &mut zbuf);
        }
    }
    // Transparent meshes: sort whole meshes far-to-near as well.
    let mut transparent_order: Vec<usize> = prepared
        .iter()
        .enumerate()
        .filter(|(_, p)| p.mesh.material.transparent)
        .map(|(i, _)| i)
        .collect();
    transparent_order.sort_by(|&a, &b| {
        let da = prepared[a]
            .view_positions
            .iter()
            .map(|v| -v.z)
            .fold(0.0f32, f32::max);
        let db = prepared[b]
            .view_positions
            .iter()
            .map(|v| -v.z)
            .fold(0.0f32, f32::max);
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in transparent_order {
        rasterize_mesh(&prepared[i], true, &mut color, &mut alpha, &mut zbuf);
    }

    // Downsample SSAA into output-resolution linear buffers.
    let out_w = width as usize;
    let out_h = height as usize;
    let mut out_rgb: Vec<[f32; 3]> = vec![[0.0; 3]; out_w * out_h];
    let mut out_a: Vec<f32> = vec![0.0; out_w * out_h];
    let ss = ssaa as usize;
    let inv_samples = 1.0 / (ss * ss) as f32;
    for oy in 0..out_h {
        for ox in 0..out_w {
            let mut rgb = [0.0f32; 3];
            let mut a = 0.0f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let iy = oy * ss + sy;
                    let ix = ox * ss + sx;
                    if iy >= rh as usize || ix >= rw as usize {
                        continue;
                    }
                    let idx = iy * rw as usize + ix;
                    let pa = alpha[idx];
                    let c = color[idx];
                    rgb[0] += c[0] * pa;
                    rgb[1] += c[1] * pa;
                    rgb[2] += c[2] * pa;
                    a += pa;
                }
            }
            let avg_a = a * inv_samples;
            let out_idx = oy * out_w + ox;
            if avg_a > 1e-6 {
                let inv = 1.0 / a;
                out_rgb[out_idx] = [rgb[0] * inv, rgb[1] * inv, rgb[2] * inv];
            }
            out_a[out_idx] = avg_a.clamp(0.0, 1.0);
        }
    }

    // Exposure.
    let exposure = camera.exposure.max(0.0);
    for c in &mut out_rgb {
        c[0] *= exposure;
        c[1] *= exposure;
        c[2] *= exposure;
    }

    // Optional bloom: extract bright pixels, blur at half resolution, add.
    if camera.bloom > 0.0 {
        let hw = (out_w + 1) / 2;
        let hh = (out_h + 1) / 2;
        let mut bright = vec![[0.0f32; 3]; hw * hh];
        let threshold = camera.bloom_threshold.max(0.0);
        for y in 0..hh {
            for x in 0..hw {
                let mut acc = [0.0f32; 3];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let px = x * 2 + dx;
                        let py = y * 2 + dy;
                        if px >= out_w || py >= out_h {
                            continue;
                        }
                        let c = out_rgb[py * out_w + px];
                        let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                        if lum > threshold {
                            let k = (lum - threshold) / lum.max(1e-6);
                            acc[0] += c[0] * k;
                            acc[1] += c[1] * k;
                            acc[2] += c[2] * k;
                        }
                    }
                }
                bright[y * hw + x] = [acc[0] * 0.25, acc[1] * 0.25, acc[2] * 0.25];
            }
        }
        let radius = ((camera.bloom_radius * 0.5) * (rw as f32 / width as f32))
            .round()
            .max(1.0) as usize
            / 2;
        let radius = radius.max(1);
        for _ in 0..3 {
            box_blur_rgb(&mut bright, hw, hh, radius);
        }
        let strength = camera.bloom;
        for y in 0..out_h {
            for x in 0..out_w {
                let fx = x as f32 * 0.5 - 0.25;
                let fy = y as f32 * 0.5 - 0.25;
                let x0 = fx.floor() as i32;
                let y0 = fy.floor() as i32;
                let tx = (fx - x0 as f32).clamp(0.0, 1.0);
                let ty = (fy - y0 as f32).clamp(0.0, 1.0);
                let sample = |ix: i32, iy: i32| -> [f32; 3] {
                    let cx = ix.clamp(0, hw as i32 - 1) as usize;
                    let cy = iy.clamp(0, hh as i32 - 1) as usize;
                    bright[cy * hw + cx]
                };
                let p00 = sample(x0, y0);
                let p10 = sample(x0 + 1, y0);
                let p01 = sample(x0, y0 + 1);
                let p11 = sample(x0 + 1, y0 + 1);
                let idx = y * out_w + x;
                for ch in 0..3 {
                    let top = p00[ch] + (p10[ch] - p00[ch]) * tx;
                    let bot = p01[ch] + (p11[ch] - p01[ch]) * tx;
                    out_rgb[idx][ch] += (top + (bot - top) * ty) * strength;
                }
            }
        }
    }

    // Tone map + sRGB encode.
    let mut img = RgbaImage::new(width, height);
    for y in 0..out_h {
        for x in 0..out_w {
            let idx = y * out_w + x;
            let c = out_rgb[idx];
            let r = linear_to_srgb(aces_tonemap(c[0]));
            let g = linear_to_srgb(aces_tonemap(c[1]));
            let b = linear_to_srgb(aces_tonemap(c[2]));
            let a = out_a[idx].clamp(0.0, 1.0);
            img.put_pixel(
                x as u32,
                y as u32,
                Rgba([
                    (r * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
                    (g * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
                    (b * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
                    (a * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
                ]),
            );
        }
    }
    img
}

#[inline]
fn lerp_view_vertex(a: &ViewVertex, b: &ViewVertex, t: f32) -> ViewVertex {
    ViewVertex {
        view: a.view.lerp(b.view, t),
        world: a.world.lerp(b.world, t),
        normal: a.normal.lerp(b.normal, t),
        uv: a.uv.lerp(b.uv, t),
    }
}

#[inline]
fn aces_tonemap(x: f32) -> f32 {
    let x = x.max(0.0);
    ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
}

fn box_blur_rgb(buf: &mut [[f32; 3]], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![[0.0f32; 3]; buf.len()];
    // Horizontal.
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            let mut count = 0.0f32;
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius).min(w - 1);
            for xx in x0..=x1 {
                let c = buf[y * w + xx];
                acc[0] += c[0];
                acc[1] += c[1];
                acc[2] += c[2];
                count += 1.0;
            }
            tmp[y * w + x] = [
                acc[0] / count.max(1.0),
                acc[1] / count.max(1.0),
                acc[2] / count.max(1.0),
            ];
        }
    }
    // Vertical.
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            let mut count = 0.0f32;
            let y0 = y.saturating_sub(radius);
            let y1 = (y + radius).min(h - 1);
            for yy in y0..=y1 {
                let c = tmp[yy * w + x];
                acc[0] += c[0];
                acc[1] += c[1];
                acc[2] += c[2];
                count += 1.0;
            }
            buf[y * w + x] = [
                acc[0] / count.max(1.0),
                acc[1] / count.max(1.0),
                acc[2] / count.max(1.0),
            ];
        }
    }
}

#[inline]
fn edge(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

#[allow(clippy::too_many_arguments)]
fn rasterize_triangle(
    tri: &ScreenTri,
    material: &CompiledMaterial,
    opacity: f32,
    lights: &[ResolvedLight],
    eye: &Vec3,
    rw: u32,
    rh: u32,
    color: &mut [[f32; 3]],
    alpha: &mut [f32],
    zbuf: Option<&mut Vec<f32>>,
    transparent: bool,
) {
    let [v0, v1, v2] = tri.v;
    let p0 = Vec2::new(v0.x, v0.y);
    let p1 = Vec2::new(v1.x, v1.y);
    let p2 = Vec2::new(v2.x, v2.y);
    let area = edge(p0, p1, p2);
    if area.abs() <= 1e-7 {
        return;
    }
    let min_x = p0.x.min(p1.x).min(p2.x).floor().max(0.0) as i32;
    let max_x = p0.x.max(p1.x).max(p2.x).ceil().min(rw as f32 - 1.0) as i32;
    let min_y = p0.y.min(p1.y).min(p2.y).floor().max(0.0) as i32;
    let max_y = p0.y.max(p1.y).max(p2.y).ceil().min(rh as f32 - 1.0) as i32;
    if max_x < min_x || max_y < min_y {
        return;
    }
    let inv_area = 1.0 / area;
    let w = rw as usize;
    let eye = *eye;
    let opacity = opacity.clamp(0.0, 1.0) * material.opacity;
    let is_transparent = transparent || material.transparent;
    let mut zbuf = zbuf;
    for py in min_y..=max_y {
        let pcy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let pcx = px as f32 + 0.5;
            let p = Vec2::new(pcx, pcy);
            let b0 = edge(p1, p2, p) * inv_area;
            let b1 = edge(p2, p0, p) * inv_area;
            let b2 = 1.0 - b0 - b1;
            if b0 < -1e-5 || b1 < -1e-5 || b2 < -1e-5 {
                continue;
            }
            let b0 = b0.max(0.0);
            let b1 = b1.max(0.0);
            let b2 = b2.max(0.0);
            let sum = b0 + b1 + b2;
            let (b0, b1, b2) = if sum > 1e-9 {
                (b0 / sum, b1 / sum, b2 / sum)
            } else {
                (0.0, 0.0, 0.0)
            };
            let idx = py as usize * w + px as usize;
            let inv_z = b0 * v0.inv_depth + b1 * v1.inv_depth + b2 * v2.inv_depth;
            if inv_z <= 1e-9 {
                continue;
            }
            let depth = 1.0 / inv_z;
            if let Some(zb) = zbuf.as_deref() {
                if depth > zb[idx] + 1e-4 {
                    continue;
                }
            }
            // Perspective-correct attribute interpolation.
            let w0 = b0 * v0.inv_depth / inv_z;
            let w1 = b1 * v1.inv_depth / inv_z;
            let w2 = b2 * v2.inv_depth / inv_z;
            let world = v0.world * w0 + v1.world * w1 + v2.world * w2;
            let normal_raw = v0.normal * w0 + v1.normal * w1 + v2.normal * w2;
            let uv = v0.uv * w0 + v1.uv * w1 + v2.uv * w2;
            let (mut srgb, sa) = if let Some(tex) = &material.texture {
                let s = tex.sample(uv.x, uv.y);
                ([s[0], s[1], s[2]], s[3])
            } else {
                (material.base_color, 1.0)
            };
            // Interpolated texture can drift slightly negative/saturated.
            srgb[0] = srgb[0].clamp(0.0, 8.0);
            srgb[1] = srgb[1].clamp(0.0, 8.0);
            srgb[2] = srgb[2].clamp(0.0, 8.0);
            let mut n = normal_raw.normalize_or_zero();
            let view_dir = (eye - world).normalize_or_zero();
            if n.length_squared() < 1e-8 {
                n = view_dir;
            }
            if n.dot(view_dir) < 0.0 {
                n = -n;
            }
            let shaded = shade_pixel(material, srgb, n, world, view_dir, lights);
            let src_alpha = (sa * opacity).clamp(0.0, 1.0);
            if is_transparent {
                if src_alpha <= 0.0 {
                    continue;
                }
                let dst = color[idx];
                let inv = 1.0 - src_alpha;
                color[idx] = [
                    shaded[0] * src_alpha + dst[0] * inv,
                    shaded[1] * src_alpha + dst[1] * inv,
                    shaded[2] * src_alpha + dst[2] * inv,
                ];
                alpha[idx] = src_alpha + alpha[idx] * inv;
                // Transparent surfaces do not write depth.
            } else {
                if let Some(zb) = zbuf.as_deref_mut() {
                    zb[idx] = depth;
                }
                color[idx] = shaded;
                alpha[idx] = 1.0;
            }
        }
    }
}

fn shade_pixel(
    material: &CompiledMaterial,
    base: [f32; 3],
    normal: Vec3,
    world: Vec3,
    view_dir: Vec3,
    lights: &[ResolvedLight],
) -> [f32; 3] {
    let base_v = Vec3::new(base[0], base[1], base[2]);
    let shininess = 2.0 + (1.0 - material.roughness).powi(2) * 180.0;
    let mut diffuse_acc = Vec3::ZERO;
    let mut spec_acc = Vec3::ZERO;
    for l in lights {
        match l.kind {
            LightKind::Ambient => {
                diffuse_acc += l.color * l.intensity;
            }
            LightKind::Directional => {
                let ld = -l.direction.normalize_or_zero();
                let raw = normal.dot(ld);
                let ndl = if material.double_sided {
                    raw.abs()
                } else {
                    raw.max(0.0)
                };
                if ndl > 0.0 || material.roughness < 1.0 {
                    diffuse_acc += l.color * (l.intensity * ndl);
                    let h = (ld + view_dir).normalize_or_zero();
                    let spec = normal.dot(h).max(0.0).powf(shininess);
                    spec_acc += l.color * (l.intensity * spec);
                }
            }
            LightKind::Point => {
                let delta = l.position - world;
                let dist = delta.length().max(1e-4);
                let ld = delta / dist;
                let raw = normal.dot(ld);
                let ndl = if material.double_sided {
                    raw.abs()
                } else {
                    raw.max(0.0)
                };
                let atten = if l.range > 0.0 {
                    1.0 / (1.0 + (dist / l.range).powi(2))
                } else {
                    1.0
                };
                if atten <= 1e-6 {
                    continue;
                }
                diffuse_acc += l.color * (l.intensity * atten * ndl);
                if ndl > 0.0 {
                    let h = (ld + view_dir).normalize_or_zero();
                    let spec = normal.dot(h).max(0.0).powf(shininess);
                    spec_acc += l.color * (l.intensity * atten * spec);
                }
            }
        }
    }
    let diffuse = base_v * diffuse_acc;
    let specular = spec_acc * material.specular * (0.15 + 0.85 * (1.0 - material.roughness));
    let emissive = if material.emissive_modulated {
        base_v * material.emissive_strength
    } else {
        Vec3::from_array(material.emissive) * material.emissive_strength
    };
    let mut out = diffuse + specular + emissive;
    if material.atmosphere_strength > 0.0 {
        let ndv = normal.dot(view_dir).max(0.0);
        let rim = (1.0 - ndv).powf(2.6);
        // Atmosphere glows more on the sunlit limb.
        let light_lum = diffuse_acc.max_element().clamp(0.0, 1.5);
        let atm = Vec3::from_array(material.atmosphere)
            * (material.atmosphere_strength * rim * (0.08 + 0.92 * light_lum));
        out += atm;
    }
    [out.x.max(0.0), out.y.max(0.0), out.z.max(0.0)]
}

// ---------------------------------------------------------------------------
// Procedural sky
// ---------------------------------------------------------------------------

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
fn hash_unit(face: u32, cx: i32, cy: i32, salt: u32) -> f32 {
    let mut h = face.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    h = h.wrapping_add((cx as u32).wrapping_mul(0xc2b2_ae35));
    h = h.wrapping_add((cy as u32).wrapping_mul(0x27d4_eb2f));
    (hash_u32(h) as f32) / (u32::MAX as f32)
}

#[inline]
fn cube_face_uv(d: Vec3) -> (u32, f32, f32) {
    let ax = d.x.abs();
    let ay = d.y.abs();
    let az = d.z.abs();
    if ax >= ay && ax >= az {
        if d.x >= 0.0 {
            (0, d.z / ax, d.y / ax)
        } else {
            (1, -d.z / ax, d.y / ax)
        }
    } else if ay >= ax && ay >= az {
        if d.y >= 0.0 {
            (2, d.x / ay, -d.z / ay)
        } else {
            (3, d.x / ay, d.z / ay)
        }
    } else if d.z >= 0.0 {
        (4, -d.x / az, d.y / az)
    } else {
        (5, d.x / az, d.y / az)
    }
}

fn sample_sky(
    dir: Vec3,
    sky: SkyKind,
    seed: u32,
    density: f32,
    nebula: f32,
    background: Vec3,
    nebula_fbm: Option<&Fbm<Perlin>>,
) -> Vec3 {
    // Deep-space base tinted by composition background (kept very dark).
    let mut col = background * 0.55 + Vec3::new(0.004, 0.006, 0.016);
    if sky == SkyKind::Space && nebula > 0.0 {
        let fbm = nebula_fbm;
        let p = [dir.x as f64 * 1.6, dir.y as f64 * 1.6, dir.z as f64 * 1.6];
        let n = match fbm {
            Some(f) => (f.get(p) * 0.5 + 0.5) as f32,
            None => 0.5,
        };
        // A soft galactic band tilted across the sky.
        let band_n = Vec3::new(0.35, 0.82, 0.45).normalize();
        let band = (-(dir.dot(band_n).powi(2)) / 0.055).exp();
        let haze = smoothstep(0.45, 0.85, n) * (0.22 + 0.78 * band);
        let neb_col = Vec3::new(0.11, 0.07, 0.24) * smoothstep(0.35, 0.75, n)
            + Vec3::new(0.04, 0.12, 0.22) * band * n;
        col += neb_col * (haze * nebula * 0.55);
    }
    if sky == SkyKind::None {
        return col;
    }
    let (face, u, v) = cube_face_uv(dir);
    // Three star layers: sparse bright stars, medium stars, dense faint dust.
    let layers: [(f32, f32, f32, f32, u32); 3] = [
        (60.0, 0.012, 0.06, 1.9, 11),
        (128.0, 0.014, 0.11, 0.8, 29),
        (256.0, 0.018, 0.19, 0.32, 47),
    ];
    let dens = density.clamp(0.0, 4.0);
    for (cells, base_density, radius, brightness, salt) in layers {
        let n = cells;
        let gx = (u * 0.5 + 0.5) * n;
        let gy = (v * 0.5 + 0.5) * n;
        let cx = gx.floor() as i32;
        let cy = gy.floor() as i32;
        let fx = gx - cx as f32;
        let fy = gy - cy as f32;
        let h0 = hash_unit(face, cx, cy, seed.wrapping_add(salt));
        if h0 < (base_density * dens).min(0.92) {
            let h1 = hash_unit(face, cx, cy, seed.wrapping_add(salt + 1));
            let h2 = hash_unit(face, cx, cy, seed.wrapping_add(salt + 2));
            let h3 = hash_unit(face, cx, cy, seed.wrapping_add(salt + 3));
            let h4 = hash_unit(face, cx, cy, seed.wrapping_add(salt + 4));
            let sx = 0.18 + 0.64 * h1;
            let sy = 0.18 + 0.64 * h2;
            let dx = fx - sx;
            let dy = fy - sy;
            let d2 = dx * dx + dy * dy;
            let r2 = radius * radius;
            if d2 < r2 * 9.0 {
                let core = (-d2 / (2.0 * r2)).exp();
                let mag = (0.25 + 0.75 * h3 * h3) * brightness;
                // Warm orange → white → blue-white stellar tint.
                let t = h4;
                let tint = Vec3::new(1.0, 0.72 + 0.26 * t, 0.5 + 0.5 * t);
                col += tint * (core * mag);
            }
        }
    }
    col
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    if (e1 - e0).abs() < 1e-9 {
        return if x < e0 { 0.0 } else { 1.0 };
    }
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
