//! Native CPU 3D rendering for MotionRust (Phase 1 / Level 11 core).
//!
//! Everything 3D-specific lives in this folder:
//! * `types`   — compiled meshes/materials/lights/camera settings
//! * `texture` — deterministic procedural texture baking (`noise` crate)
//! * `mesh`    — procedural primitives + inline mesh triangulation
//! * `compile` — AST → compiled scene data
//! * `render`  — perspective camera, z-buffer, shading, sky, bloom, tone map
//!
//! MotionScript parsing/validation/IR compilation stays in `lang/`; the scene
//! renderer is invoked from `render.rs` on evaluated objects, so the pipeline
//! is otherwise identical to 2D compositions.

pub mod compile;
pub mod mesh;
pub mod render;
pub mod texture;
pub mod types;

pub use compile::{compile_light, compile_mesh, resolve_linear_color};
pub use render::{render_scene, LightInstance, MeshInstance, SceneCamera};
pub use types::{
    Camera3dSettings, CompiledLight, CompiledMaterial, CompiledMesh, LightKind, SkyKind, Transform3,
};
