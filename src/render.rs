//! Renderer: draws evaluated scene objects (from the timeline evaluator
//! or direct composition evaluation) onto an [`RgbaImage`] using the 2D
//! graphics engine — vector shapes with gradient/pattern fills and
//! multi-pass strokes, clipped paths, full text layout, and transformed
//! images. The renderer consumes only evaluated state, never raw YAML.

use ab_glyph::PxScale;
use anyhow::{anyhow, Context, Result};
use image::{DynamicImage, Rgba, RgbaImage};
use imageproc::drawing::draw_text_mut;
use std::{fs, path::Path};

use crate::assets::AssetCache;
use crate::graphics::paint::Paint;
use crate::graphics::path::{trim_subpaths, Path as GPath, SubPath};
use crate::graphics::raster::{draw_textured_quad, fill_subpaths, stroke_subpaths, Affine};
use crate::graphics::text::{
    glyph_outline_path, layout_on_path, layout_text, load_font_with_fallbacks, visible_glyphs,
    LayoutOptions, RevealMode, StyledRun,
};
use crate::graphics::StrokePaint;
use crate::lang::ir::{
    CompiledCamera, CompiledComposition, CompiledProject, CompiledSprite, CompiledSpriteState,
    CompiledTransition, ObjectKind, SpriteAnim,
};
use crate::lang::units::RgbaColor;
use crate::timeline::{
    evaluate_compiled_composition, EvaluatedObjectState, EvaluatedTimelineState, TimelineEvaluator,
};

fn to_rgba(c: RgbaColor) -> Rgba<u8> {
    Rgba([c.r, c.g, c.b, c.a])
}

/// Apply a 2D camera view to a rendered frame.
///
/// Forward mapping: `screen = target + R(rot) * ((world - target - position) * zoom)`.
/// Zoom > 1 magnifies about the canvas-space `target` point; `position` pans the
/// camera (scene shifts opposite); `rotation_deg[2]` rolls around `target`.
/// Samples via inverse mapping + bilinear interpolation; pixels whose source
/// falls outside the frame are filled with `fill` (composition background for
/// full frames, transparent for timeline clip targets).
pub fn apply_camera_view(
    src: &RgbaImage,
    camera: &crate::animation::CameraState,
    fill: Rgba<u8>,
) -> RgbaImage {
    if CompiledCamera::is_identity(camera) {
        return src.clone();
    }
    let width = src.width();
    let height = src.height();
    let mut out = RgbaImage::from_pixel(width, height, fill);
    let zoom = camera.zoom.max(1e-6);
    let rot = camera.rotation_deg[2].to_radians();
    let (sin_r, cos_r) = rot.sin_cos();
    let pivot_x = camera.target[0];
    let pivot_y = camera.target[1];
    let pan_x = camera.position[0];
    let pan_y = camera.position[1];
    let w = width as i64;
    let h = height as i64;
    for y in 0..height {
        for x in 0..width {
            // Destination pixel centre in canvas space.
            let sx = x as f64 + 0.5;
            let sy = y as f64 + 0.5;
            // Inverse of the forward view transform: screen → world.
            let dx = (sx - pivot_x) / zoom;
            let dy = (sy - pivot_y) / zoom;
            let wx = pivot_x + pan_x + dx * cos_r + dy * sin_r;
            let wy = pivot_y + pan_y - dx * sin_r + dy * cos_r;
            if wx < 0.0 || wy < 0.0 || wx >= width as f64 || wy >= height as f64 {
                continue;
            }
            // Continuous pixel index coordinates (pixel centres at +0.5).
            let fx = wx - 0.5;
            let fy = wy - 0.5;
            let x0 = fx.floor() as i64;
            let y0 = fy.floor() as i64;
            let tx = fx - x0 as f64;
            let ty = fy - y0 as f64;
            let sample = |ix: i64, iy: i64| -> [f64; 4] {
                let cx = ix.clamp(0, w - 1) as u32;
                let cy = iy.clamp(0, h - 1) as u32;
                let p = src.get_pixel(cx, cy).0;
                [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]
            };
            let p00 = sample(x0, y0);
            let p10 = sample(x0 + 1, y0);
            let p01 = sample(x0, y0 + 1);
            let p11 = sample(x0 + 1, y0 + 1);
            let mut rgba = [0u8; 4];
            for c in 0..4 {
                let top = p00[c] + (p10[c] - p00[c]) * tx;
                let bottom = p01[c] + (p11[c] - p01[c]) * tx;
                let v = top + (bottom - top) * ty;
                rgba[c] = v.round().clamp(0.0, 255.0) as u8;
            }
            out.put_pixel(x, y, Rgba(rgba));
        }
    }
    out
}

pub fn render_composition(comp: &CompiledComposition, time: f64, output: &Path) -> Result<()> {
    let mut cache = AssetCache::new();
    let canvas = render_composition_image(comp, time, &mut cache)?;
    save_canvas(&canvas, output)
}

/// Render a standalone composition at `time` into an in-memory image.
pub fn render_composition_image(
    comp: &CompiledComposition,
    time: f64,
    cache: &mut AssetCache,
) -> Result<RgbaImage> {
    let objects = evaluate_compiled_composition(comp, time);
    let mut canvas = RgbaImage::from_pixel(comp.width, comp.height, to_rgba(comp.background));
    // Native 3D pass (meshes + lights) renders behind 2D overlay objects in
    // the same composition, using the shared pipeline's evaluated state.
    render_3d_objects(
        &mut canvas,
        &objects,
        comp.camera.as_ref(),
        comp.fps,
        time,
        comp.background,
    )?;
    for obj in &objects {
        if !obj.visible {
            continue;
        }
        // An object with an effect stack draws into its own layer so the effect
        // applies to that object alone, then composites back.
        let needs_isolation =
            obj.blend_mode != crate::lang::ir::BlendMode::Normal || !obj.effects.is_empty();
        if !needs_isolation {
            draw_evaluated_object(&mut canvas, obj, cache)?;
            continue;
        }
        let mut object_target = RgbaImage::new(comp.width, comp.height);
        draw_evaluated_object(&mut object_target, obj, cache)?;
        if !obj.effects.is_empty() {
            obj.effects.apply(&mut object_target, time);
        }
        if obj.blend_mode == crate::lang::ir::BlendMode::Normal {
            crate::compositing::composite(
                &mut canvas,
                &object_target,
                crate::compositing::CompositeParams::default(),
            );
        } else {
            crate::compositing::composite(
                &mut canvas,
                &object_target,
                crate::compositing::CompositeParams {
                    opacity: 1.0,
                    blend: obj.blend_mode.to_compositing(),
                },
            );
        }
    }
    comp.effects.apply(&mut canvas, time);
    comp.characters
        .render(&mut canvas, time as f32, Path::new("."))
        .map_err(|e| anyhow!("rendering character rigs: {e}"))?;
    let mut physics_cache = comp
        .physics_cache
        .lock()
        .map_err(|_| anyhow!("physics cache lock poisoned"))?;
    comp.physics
        .render_cached(&mut canvas, time, comp.fps, &mut physics_cache)
        .map_err(|e| anyhow!("rendering physics scene: {e}"))?;
    if let Some(cam) = &comp.camera {
        if !cam.is_perspective() {
            let state = cam.evaluate(time, comp.fps);
            if !CompiledCamera::is_identity(&state) {
                canvas = apply_camera_view(&canvas, &state, to_rgba(comp.background));
            }
        }
    }
    Ok(canvas)
}

/// Render the native 3D pass for any visible mesh/light objects in `objects`.
/// Returns `true` when a 3D pass was rendered (and `canvas` replaced).
pub(crate) fn render_3d_objects(
    canvas: &mut RgbaImage,
    objects: &[EvaluatedObjectState],
    camera: Option<&CompiledCamera>,
    fps: f64,
    time: f64,
    background: RgbaColor,
) -> Result<bool> {
    use crate::three_d::{Camera3dSettings, LightInstance, MeshInstance, SceneCamera, Transform3};

    let has_mesh = objects
        .iter()
        .any(|o| o.visible && o.mesh.is_some() && o.kind == ObjectKind::Mesh);
    if !has_mesh {
        return Ok(false);
    }
    let meshes: Vec<MeshInstance<'_>> = objects
        .iter()
        .filter(|o| o.visible && o.mesh.is_some() && o.kind == ObjectKind::Mesh)
        .map(|o| MeshInstance {
            mesh: o.mesh.as_deref().expect("checked is_some"),
            transform: Transform3 {
                position: [o.position[0], o.position[1], o.z],
                rotation_deg: [o.rotation_x_deg, o.rotation_y_deg, o.rotation_deg],
                scale: [o.scale[0], o.scale[1], o.scale_z],
            },
            opacity: o.opacity,
        })
        .collect();
    let lights: Vec<LightInstance<'_>> = objects
        .iter()
        .filter(|o| o.visible && o.light.is_some() && o.kind == ObjectKind::Light)
        .map(|o| LightInstance {
            light: o.light.as_deref().expect("checked is_some"),
            position: [o.position[0], o.position[1], o.z],
            direction: o
                .light
                .as_deref()
                .map(|l| l.direction)
                .unwrap_or([0.0, -1.0, 0.0]),
        })
        .collect();

    let (state, settings): (crate::animation::CameraState, Camera3dSettings) = match camera {
        Some(cam) if cam.is_perspective() => (cam.evaluate(time, fps), cam.settings3d.clone()),
        _ => (
            crate::animation::CameraState::default(),
            Camera3dSettings::default(),
        ),
    };
    let scene_camera = SceneCamera {
        position: [
            state.position[0] as f32,
            state.position[1] as f32,
            state.position[2] as f32,
        ],
        target: [
            state.target[0] as f32,
            state.target[1] as f32,
            state.target[2] as f32,
        ],
        rotation_deg: [
            state.rotation_deg[0] as f32,
            state.rotation_deg[1] as f32,
            state.rotation_deg[2] as f32,
        ],
        fov_deg: state.fov_deg as f32,
        near: settings.near,
        far: settings.far,
        sky: settings.sky,
        sky_density: settings.sky_density,
        sky_seed: settings.sky_seed,
        sky_nebula: settings.sky_nebula,
        bloom: settings.bloom,
        bloom_threshold: settings.bloom_threshold,
        bloom_radius: settings.bloom_radius,
        exposure: settings.exposure,
        ssaa: settings.ssaa,
    };
    let image = crate::three_d::render_scene(
        canvas.width(),
        canvas.height(),
        &meshes,
        &lights,
        &scene_camera,
        background,
    );
    *canvas = image;
    Ok(true)
}

pub fn render_timeline_at(
    project: &CompiledProject,
    timeline_id: Option<&str>,
    time: f64,
    output: &Path,
) -> Result<EvaluatedTimelineState> {
    let mut media_cache = crate::media::MediaCache::default();
    render_timeline_at_with_media(project, timeline_id, time, output, &mut media_cache)
}

pub fn render_timeline_at_with_media(
    project: &CompiledProject,
    timeline_id: Option<&str>,
    time: f64,
    output: &Path,
    media_cache: &mut crate::media::MediaCache,
) -> Result<EvaluatedTimelineState> {
    let evaluator = TimelineEvaluator::new(project);
    let state = evaluator.evaluate_at(timeline_id, time)?;
    let mut cache = AssetCache::new();
    render_evaluated_timeline_with_media(project, &state, &mut cache, media_cache, output)?;
    Ok(state)
}

pub fn render_evaluated_timeline(
    project: &CompiledProject,
    state: &EvaluatedTimelineState,
    cache: &mut AssetCache,
    output: &Path,
) -> Result<()> {
    let mut media_cache = crate::media::MediaCache::default();
    render_evaluated_timeline_with_media(project, state, cache, &mut media_cache, output)
}

pub fn render_evaluated_timeline_with_media(
    project: &CompiledProject,
    state: &EvaluatedTimelineState,
    cache: &mut AssetCache,
    media_cache: &mut crate::media::MediaCache,
    output: &Path,
) -> Result<()> {
    let canvas = render_evaluated_timeline_image_with_media(project, state, cache, media_cache)?;
    save_canvas(&canvas, output)
}

/// Render an evaluated timeline state into an in-memory image.
pub fn render_evaluated_timeline_image(
    project: &CompiledProject,
    state: &EvaluatedTimelineState,
    cache: &mut AssetCache,
) -> Result<RgbaImage> {
    let mut media_cache = crate::media::MediaCache::default();
    render_evaluated_timeline_image_with_media(project, state, cache, &mut media_cache)
}

/// Render a timeline frame with a caller-owned decoded video-frame cache.
pub fn render_evaluated_timeline_image_with_media(
    project: &CompiledProject,
    state: &EvaluatedTimelineState,
    cache: &mut AssetCache,
    media_cache: &mut crate::media::MediaCache,
) -> Result<RgbaImage> {
    let mut targets = crate::compositing::RenderTargetPool::with_limit(24);
    let mut image = render_evaluated_timeline_image_with_pool(
        project,
        state,
        cache,
        &mut targets,
        media_cache,
    )?;
    if let Some(composition) = project.composition(None) {
        composition
            .characters
            .render(
                &mut image,
                state.effective_time_seconds as f32,
                Path::new("."),
            )
            .map_err(|error| anyhow!("rendering timeline character rigs: {error}"))?;
        let mut physics_cache = composition
            .physics_cache
            .lock()
            .map_err(|_| anyhow!("physics cache lock poisoned"))?;
        composition
            .physics
            .render_cached(
                &mut image,
                state.effective_time_seconds,
                project.settings.fps,
                &mut physics_cache,
            )
            .map_err(|error| anyhow!("rendering timeline physics scene: {error}"))?;
    }
    Ok(image)
}

fn render_evaluated_timeline_image_with_pool(
    project: &CompiledProject,
    state: &EvaluatedTimelineState,
    cache: &mut AssetCache,
    targets: &mut crate::compositing::RenderTargetPool,
    media_cache: &mut crate::media::MediaCache,
) -> Result<RgbaImage> {
    use crate::compositing::{composite, CompositeParams};
    let bg = state.background.unwrap_or(project.settings.background);
    let mut canvas =
        RgbaImage::from_pixel(project.settings.width, project.settings.height, to_rgba(bg));

    // Render clip contents into isolated targets first. This is essential for
    // correct track opacity/blending: opacity is applied once to the completed
    // track, not independently to every object in it.
    for track in &state.tracks {
        if !track.visible || track.opacity <= 0.0 {
            continue;
        }
        let mut track_target = targets.acquire(project.settings.width, project.settings.height);
        for clip in &track.active_clips {
            if !clip.effective_visible || clip.effective_opacity <= 0.0 {
                continue;
            }
            let mut clip_target = targets.acquire(project.settings.width, project.settings.height);
            if let Some(nested) = &clip.nested_timeline {
                let nested_frame = render_evaluated_timeline_image_with_pool(
                    project,
                    nested,
                    cache,
                    targets,
                    media_cache,
                )?;
                composite(&mut clip_target, &nested_frame, CompositeParams::default());
            } else {
                let (source_camera, source_fps) = match &clip.source {
                    crate::timeline::ClipSource::Composition { id } => project
                        .composition(Some(id))
                        .map(|c| (c.camera.as_ref(), c.fps))
                        .unwrap_or((None, project.settings.fps)),
                    _ => (None, project.settings.fps),
                };
                render_3d_objects(
                    &mut clip_target,
                    &clip.objects,
                    source_camera,
                    source_fps,
                    clip.time_map.source_time_seconds,
                    RgbaColor {
                        r: 0,
                        g: 0,
                        b: 0,
                        a: 0,
                    },
                )?;
                for obj in &clip.objects {
                    if !obj.visible {
                        continue;
                    }
                    if obj.blend_mode == crate::lang::ir::BlendMode::Normal {
                        draw_evaluated_object(&mut clip_target, obj, cache)?;
                    } else {
                        let mut object_target =
                            targets.acquire(project.settings.width, project.settings.height);
                        draw_evaluated_object(&mut object_target, obj, cache)?;
                        composite(
                            &mut clip_target,
                            &object_target,
                            CompositeParams {
                                opacity: 1.0,
                                blend: obj.blend_mode.to_compositing(),
                            },
                        );
                        targets.release(object_target);
                    }
                }
            }
            crate::media::composite_video_clip(
                project,
                &state.timeline_id,
                track,
                clip,
                &mut clip_target,
                media_cache,
            )?;
            if let crate::timeline::ClipSource::Composition { id } = &clip.source {
                if let Some(source_comp) = project.composition(Some(id)) {
                    if let Some(cam) = &source_comp.camera {
                        if !cam.is_perspective() {
                            let state =
                                cam.evaluate(clip.time_map.source_time_seconds, source_comp.fps);
                            if !CompiledCamera::is_identity(&state) {
                                clip_target =
                                    apply_camera_view(&clip_target, &state, Rgba([0, 0, 0, 0]));
                            }
                        }
                    }
                    source_comp
                        .effects
                        .apply(&mut clip_target, clip.time_map.source_time_seconds);
                }
            }
            composite(
                &mut track_target,
                &clip_target,
                CompositeParams {
                    opacity: clip.effective_opacity,
                    blend: clip.blend_mode.to_compositing(),
                },
            );
            targets.release(clip_target);
        }
        composite(
            &mut canvas,
            &track_target,
            CompositeParams {
                opacity: track.opacity,
                blend: track.blend_mode.to_compositing(),
            },
        );
        targets.release(track_target);
    }

    // Composition-only evaluation has no tracks. Keep its established flat path.
    if state.tracks.is_empty() {
        render_3d_objects(
            &mut canvas,
            &state.scene_objects,
            project.composition(None).and_then(|c| c.camera.as_ref()),
            project.settings.fps,
            state.effective_time_seconds,
            bg,
        )?;
        for obj in &state.scene_objects {
            if obj.visible {
                draw_evaluated_object(&mut canvas, obj, cache)?;
            }
        }
    }
    Ok(canvas)
}

fn save_canvas(canvas: &RgbaImage, output: &Path) -> Result<()> {
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    DynamicImage::ImageRgba8(canvas.clone())
        .save(output)
        .with_context(|| format!("saving {}", output.display()))?;
    Ok(())
}

fn object_affine(obj: &EvaluatedObjectState) -> Affine {
    Affine::from_object(
        [obj.position[0] as f64, obj.position[1] as f64],
        [obj.anchor[0] as f64, obj.anchor[1] as f64],
        [obj.scale[0] as f64, obj.scale[1] as f64],
        obj.rotation_deg as f64,
    )
}

fn clip_world(obj: &EvaluatedObjectState, affine: &Affine) -> Option<Vec<SubPath>> {
    obj.clip_path.as_ref().map(|p| {
        let subs = p.flatten(0.25);
        affine.transform_subpaths(&subs)
    })
}

fn draw_evaluated_object(
    canvas: &mut RgbaImage,
    obj: &EvaluatedObjectState,
    cache: &mut AssetCache,
) -> Result<()> {
    match &obj.kind {
        ObjectKind::Group | ObjectKind::Null | ObjectKind::Custom(_) => Ok(()),
        ObjectKind::Mesh | ObjectKind::Light => Ok(()),
        ObjectKind::Text => draw_text_object(canvas, obj),
        ObjectKind::Image | ObjectKind::Sprite => draw_image_object(canvas, obj, cache),
        _ => {
            draw_vector_object(canvas, obj);
            Ok(())
        }
    }
}

fn fallback_shape_path(obj: &EvaluatedObjectState) -> GPath {
    let w = obj.size[0].max(0.0) as f64;
    let h = obj.size[1].max(0.0) as f64;
    match &obj.kind {
        ObjectKind::Circle => {
            let r = obj
                .radius
                .map(|rv| rv as f64)
                .unwrap_or_else(|| w.min(h) / 2.0);
            GPath::circle(w / 2.0, h / 2.0, r.max(0.0))
        }
        ObjectKind::Ellipse => GPath::ellipse(w / 2.0, h / 2.0, w / 2.0, h / 2.0),
        ObjectKind::Line => GPath::polyline(&[[0.0, h / 2.0], [w, h / 2.0]], false),
        ObjectKind::Polygon => GPath::regular_polygon(w / 2.0, h / 2.0, w.min(h) / 2.0, 6, 0.0),
        ObjectKind::Star => GPath::star(w / 2.0, h / 2.0, w.min(h) / 2.0, w.min(h) / 4.0, 5, 0.0),
        _ => {
            let cr = obj.radius.map(|rv| rv as f64).unwrap_or(0.0);
            GPath::rect(0.0, 0.0, w, h, cr)
        }
    }
}

fn draw_vector_object(canvas: &mut RgbaImage, obj: &EvaluatedObjectState) {
    let mut subs_local: Vec<SubPath> = if let Some(pp) = &obj.path_points {
        vec![SubPath::new(pp.points.clone(), pp.closed)]
    } else if let Some(p) = &obj.shape_path {
        p.flatten(0.25)
    } else {
        fallback_shape_path(obj).flatten(0.25)
    };
    for trim in &obj.trims {
        subs_local = trim_subpaths(&subs_local, trim.start, trim.end, trim.offset);
    }
    if subs_local.is_empty() {
        return;
    }
    let affine = object_affine(obj);
    let inv = affine.invert().unwrap_or_else(Affine::identity);
    let subs_world = affine.transform_subpaths(&subs_local);
    let clip_owned = clip_world(obj, &affine);
    let clip_arg = clip_owned.as_ref().map(|v| (v.as_slice(), obj.fill_rule));

    let fill_paint: Option<Paint> = obj
        .fill_paint
        .clone()
        .or_else(|| obj.fill.or(obj.color).map(Paint::Solid));
    if let Some(paint) = fill_paint {
        let sampler = {
            let paint = paint.clone();
            move |world_p: [f64; 2]| paint.sample(inv.apply(world_p))
        };
        fill_subpaths(
            canvas,
            &subs_world,
            obj.fill_rule,
            &sampler,
            obj.opacity as f64,
            clip_arg,
        );
    }

    let mut strokes: Vec<StrokePaint> = obj.strokes.clone();
    if strokes.is_empty() {
        if let Some(c) = obj.stroke {
            strokes.push(StrokePaint {
                paint: Paint::Solid(c),
                width: obj.stroke_width.unwrap_or(1.0) as f64,
                ..StrokePaint::default()
            });
        }
    }
    for stroke in &strokes {
        if !stroke.is_visible() {
            continue;
        }
        let sampler = {
            let paint = stroke.paint.clone();
            move |world_p: [f64; 2]| paint.sample(inv.apply(world_p))
        };
        stroke_subpaths(
            canvas,
            &subs_world,
            stroke,
            &sampler,
            obj.opacity as f64,
            clip_arg,
        );
    }
}

fn reveal_progress(obj: &EvaluatedObjectState) -> (RevealMode, f64) {
    match &obj.reveal {
        Some(r) => {
            let t = obj.source_time_seconds;
            let p = if r.duration_seconds > f64::EPSILON {
                ((t - r.start_seconds) / r.duration_seconds).clamp(0.0, 1.0)
            } else if t >= r.start_seconds {
                1.0
            } else {
                0.0
            };
            (r.mode, p)
        }
        None => (RevealMode::None, 1.0),
    }
}

fn draw_glyph_outline(
    canvas: &mut RgbaImage,
    outline: &GPath,
    glyph_affine: &Affine,
    color: RgbaColor,
    opacity: f64,
    clip: Option<(&[SubPath], crate::graphics::FillRule)>,
) {
    if outline.is_empty() {
        return;
    }
    let subs = outline.flatten(0.1);
    if subs.is_empty() {
        return;
    }
    let world = glyph_affine.transform_subpaths(&subs);
    let sampler = {
        let c = [
            color.r as f64 / 255.0,
            color.g as f64 / 255.0,
            color.b as f64 / 255.0,
            color.a as f64 / 255.0,
        ];
        move |_p: [f64; 2]| c
    };
    fill_subpaths(
        canvas,
        &world,
        crate::graphics::FillRule::NonZero,
        &sampler,
        opacity,
        clip,
    );
}

#[allow(clippy::too_many_lines)]
fn draw_text_object(canvas: &mut RgbaImage, obj: &EvaluatedObjectState) -> Result<()> {
    let default_color = obj
        .color
        .or(obj.fill)
        .unwrap_or(RgbaColor::new(255, 255, 255, 255));
    let default_size = obj.font_size.unwrap_or(48.0) as f64;

    let load = |primary: &Path| -> Result<ab_glyph::FontArc> {
        load_font_with_fallbacks(primary, &obj.font_fallback_paths, obj.font_weight)
            .map_err(|e| anyhow!(e))
    };

    let mut runs: Vec<StyledRun> = Vec::new();
    if !obj.spans.is_empty() {
        for span in &obj.spans {
            let primary = span.font_path.as_ref().or(obj.font_path.as_ref());
            let Some(primary) = primary else {
                eprintln!(
                    "warning: text span in object '{}' has no font; skipping span",
                    obj.id
                );
                continue;
            };
            let font = load(primary)?;
            runs.push(StyledRun {
                text: span.text.clone(),
                font,
                font_size: span.font_size.map(|v| v as f64).unwrap_or(default_size),
                color: span.color,
            });
        }
    } else {
        let Some(text) = &obj.text else {
            return Ok(());
        };
        let Some(primary) = &obj.font_path else {
            eprintln!(
                "warning: text object '{}' has no style.font; skipping text",
                obj.id
            );
            return Ok(());
        };
        let font = load(primary)?;
        runs.push(StyledRun {
            text: text.clone(),
            font,
            font_size: default_size,
            color: None,
        });
    }
    if runs.is_empty() {
        return Ok(());
    }

    let (reveal_mode, progress) = reveal_progress(obj);
    let affine = object_affine(obj);
    let clip_owned = clip_world(obj, &affine);
    let clip_arg = clip_owned.as_ref().map(|v| (v.as_slice(), obj.fill_rule));

    // Text on a path.
    if let Some(tp) = &obj.text_path {
        let subs = tp.flatten(0.25);
        let glyphs = layout_on_path(
            &runs,
            &subs,
            obj.letter_spacing as f64,
            obj.text_path_offset,
        );
        let total = glyphs.len();
        // Word indices for word-mode reveals.
        let mut word_indices: Vec<usize> = Vec::with_capacity(total);
        let mut word = 0usize;
        let mut in_word = false;
        for g in &glyphs {
            let is_space = g.ch == ' ' || g.ch == '\t';
            if is_space {
                if in_word {
                    word += 1;
                    in_word = false;
                }
            } else {
                in_word = true;
            }
            word_indices.push(word);
        }
        let total_words = word_indices.last().copied().map(|w| w + 1).unwrap_or(0);
        for (i, glyph) in glyphs.iter().enumerate() {
            let visible = match reveal_mode {
                RevealMode::None => true,
                RevealMode::Characters => {
                    progress >= 1.0
                        || (total > 0
                            && glyph.char_index < (progress * total as f64).floor() as usize)
                }
                RevealMode::Words => {
                    progress >= 1.0
                        || (total_words > 0
                            && word_indices[i] < (progress * total_words as f64).floor() as usize)
                }
                RevealMode::Lines => progress > 0.0, // single line on a path
            };
            if !visible {
                continue;
            }
            let run = &runs[glyph.run_index];
            let color = run.color.unwrap_or(default_color);
            let outline = glyph_outline_path(&glyph.font, glyph.glyph_id, glyph.font_size);
            let glyph_affine = affine
                .compose(&Affine::translate(glyph.point[0], glyph.point[1]))
                .compose(&Affine::rotate_deg(glyph.angle_rad.to_degrees()));
            draw_glyph_outline(
                canvas,
                &outline,
                &glyph_affine,
                color,
                obj.opacity as f64,
                clip_arg,
            );
        }
        return Ok(());
    }

    // Normal (multi-line) layout.
    //
    // When no `size` was authored the object carries a placeholder 160x100 box.
    // Anchoring against that phantom box shifts text away from its declared
    // position (e.g. `anchor: center` moved a label 50px up), so an unauthored
    // text box lays out with no box width and anchors to its measured glyph
    // bounds instead.
    let authored_box = obj.size_authored;
    let opts = LayoutOptions {
        align: obj.align,
        letter_spacing: obj.letter_spacing as f64,
        line_height: if obj.line_height > 0.0 {
            obj.line_height as f64
        } else {
            1.2
        },
        box_width: if authored_box {
            obj.size[0] as f64
        } else {
            0.0
        },
        max_width: obj.max_width.map(|v| v as f64),
    };
    let layout = layout_text(&runs, &opts);
    // Anchor offset: with an authored box the horizontal anchor refers to the
    // box, and the vertical anchor must centre the laid-out lines inside it —
    // otherwise a short caption sits against the top of a tall box. Scaling the
    // leftover space by the anchor fraction keeps top/bottom anchors exact.
    let anchor = if authored_box {
        let box_h = obj.size[1] as f64;
        let leftover = (box_h - layout.height).max(0.0);
        let v_frac = if box_h > 0.0 {
            obj.anchor[1] as f64 / box_h
        } else {
            0.0
        };
        [
            obj.anchor[0] as f64,
            obj.anchor[1] as f64 - leftover * v_frac,
        ]
    } else {
        [
            (obj.anchor[0] as f64 / obj.size[0].max(1e-6) as f64) * layout.width,
            (obj.anchor[1] as f64 / obj.size[1].max(1e-6) as f64) * layout.height,
        ]
    };
    let visible = visible_glyphs(&layout, reveal_mode, progress);

    let rotated_or_scaled = obj.rotation_deg.abs() > f32::EPSILON
        || (obj.scale[0] - 1.0).abs() > 1e-6
        || (obj.scale[1] - 1.0).abs() > 1e-6;
    let use_outline = rotated_or_scaled || clip_owned.is_some();

    if !use_outline {
        // Fast horizontal path: draw whole run segments with draw_text_mut.
        let scale_x = obj.scale[0] as f64;
        let scale_y = obj.scale[1] as f64;
        let with_spacing = obj.letter_spacing != 0.0;
        let mut i = 0;
        while i < visible.len() {
            let first = visible[i];
            if first.ch == ' ' || first.ch == '\t' {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            if !with_spacing {
                while j < visible.len() {
                    let g = visible[j];
                    if g.line_index != first.line_index
                        || g.run_index != first.run_index
                        || g.char_index != visible[j - 1].char_index + 1
                    {
                        break;
                    }
                    j += 1;
                }
            }
            let run = &runs[first.run_index];
            let color = run.color.unwrap_or(default_color);
            let mut rgba = to_rgba(color);
            rgba.0[3] = (rgba.0[3] as f64 * obj.opacity as f64).round() as u8;
            let line = &layout.lines[first.line_index];
            let line_top_local = line.baseline_y - line.ascent;
            let draw_group = |canvas: &mut RgbaImage, glyph_x: f64, text: &str| {
                let wx = obj.position[0] as f64 + (glyph_x - anchor[0]) * scale_x;
                let wy = obj.position[1] as f64 + (line_top_local - anchor[1]) * scale_y;
                draw_text_mut(
                    canvas,
                    rgba,
                    wx.round() as i32,
                    wy.round() as i32,
                    PxScale::from(first.font_size as f32),
                    &run.font,
                    text,
                );
            };
            if with_spacing {
                draw_group(canvas, first.x, &first.ch.to_string());
            } else {
                let text: String = visible[i..j].iter().map(|g| g.ch).collect();
                draw_group(canvas, first.x, &text);
            }
            i = j;
        }
        return Ok(());
    }

    // Outline path (rotated / scaled / clipped text).
    for glyph in &visible {
        let run = &runs[glyph.run_index];
        let color = run.color.unwrap_or(default_color);
        let outline = glyph_outline_path(&glyph.font, glyph.glyph_id, glyph.font_size);
        let line = &layout.lines[glyph.line_index];
        let glyph_affine = affine.compose(&Affine::translate(glyph.x, line.baseline_y));
        draw_glyph_outline(
            canvas,
            &outline,
            &glyph_affine,
            color,
            obj.opacity as f64,
            clip_arg,
        );
    }
    Ok(())
}

fn draw_image_object(
    canvas: &mut RgbaImage,
    obj: &EvaluatedObjectState,
    cache: &mut AssetCache,
) -> Result<()> {
    // Resolve the frame to draw: a sprite sheet cell, a sequence frame, or a
    // single/animated image (GIF) selected by the object's source time.
    let frame: RgbaImage;
    if let Some(sprite) = &obj.sprite {
        let Some(sheet) = &obj.image_path else {
            return Ok(());
        };
        let idx = current_sprite_frame(sprite, obj.source_time_seconds);
        let fw = sprite.frame_w.max(1.0) as u32;
        let fh = sprite.frame_h.max(1.0) as u32;
        frame = cache.get_sprite_frame(sheet, idx, fw, fh, sprite.columns)?;
    } else if let Some(seq) = &obj.sequence {
        let seq_data = cache.get_sequence(&seq.pattern, seq.start, seq.count, seq.fps)?;
        let idx = current_sequence_frame(seq_data, obj.source_time_seconds);
        frame = seq_data.frames[idx].clone();
    } else {
        let Some(path) = &obj.image_path else {
            return Ok(());
        };
        frame = cache.get_frame(path, obj.source_time_seconds)?;
    }

    let (iw, ih) = (frame.width() as f64, frame.height() as f64);
    if iw <= 0.0 || ih <= 0.0 {
        return Ok(());
    }
    let w = if obj.size[0] > 0.0 {
        obj.size[0] as f64
    } else {
        iw
    };
    let h = if obj.size[1] > 0.0 {
        obj.size[1] as f64
    } else {
        ih
    };
    let affine = object_affine(obj);
    let total = affine.compose(&Affine::scale(w / iw, h / ih));
    let clip_owned = clip_world(obj, &affine);
    let clip_arg = clip_owned.as_ref().map(|v| (v.as_slice(), obj.fill_rule));
    draw_textured_quad(canvas, &frame, &total, obj.opacity as f64, clip_arg);
    Ok(())
}

/// Index into a sprite animation's frame list at source time `t`.
fn current_sprite_frame(sprite: &CompiledSprite, t: f64) -> u32 {
    match &sprite.anim {
        SpriteAnim::Frames {
            frames,
            fps,
            looping,
        } => frame_index(frames, t, *fps, *looping),
        SpriteAnim::States {
            states,
            initial,
            transitions,
        } => {
            let (name, local_t) = active_state(states, initial, transitions, t);
            let state = states
                .iter()
                .find(|s| s.name == name)
                .or_else(|| states.first());
            match state {
                Some(s) => frame_index(&s.frames, local_t, s.fps, s.looping),
                None => 0,
            }
        }
    }
}

fn frame_index(frames: &[u32], t: f64, fps: f64, looping: bool) -> u32 {
    if frames.is_empty() {
        return 0;
    }
    let fps = if fps.is_finite() && fps > 0.0 {
        fps
    } else {
        24.0
    };
    let fi = (t.max(0.0) * fps).floor() as usize;
    if looping {
        frames[fi % frames.len()]
    } else {
        frames[fi.min(frames.len() - 1)]
    }
}

/// Resolve the active sprite state and local time at `t` by walking timed
/// transitions from the initial state.
fn active_state(
    _states: &[CompiledSpriteState],
    initial: &str,
    transitions: &[CompiledTransition],
    t: f64,
) -> (String, f64) {
    let mut current = initial.to_string();
    let mut state_time = 0.0f64;
    let mut steps = 0u32;
    const MAX_STEPS: u32 = 100_000;
    loop {
        if steps >= MAX_STEPS {
            break;
        }
        let mut progressed = false;
        for tr in transitions {
            if tr.from == current && t >= state_time + tr.after_seconds {
                current = tr.to.clone();
                state_time += tr.after_seconds;
                progressed = true;
                break;
            }
        }
        if !progressed || state_time >= t {
            break;
        }
        steps += 1;
    }
    (current, (t - state_time).max(0.0))
}

/// Index into a loaded sequence's frames at source time `t`.
fn current_sequence_frame(seq: &crate::assets::Sequence, t: f64) -> usize {
    if seq.frames.is_empty() {
        return 0;
    }
    let fps = if seq.fps.is_finite() && seq.fps > 0.0 {
        seq.fps
    } else {
        24.0
    };
    (t.max(0.0) * fps).floor() as usize % seq.frames.len()
}
