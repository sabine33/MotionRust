#![allow(clippy::type_complexity, clippy::needless_range_loop)]
//! Deterministic 2D character rigs: hierarchical bones, FK, two-bone IK,
//! weighted mesh deformation, clip blending, state machines, facial controls,
//! sprite atlases and retargeting primitives.
use crate::physics::{follow, look_at};
use image::{imageops, Rgba, RgbaImage};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq)]
pub struct Vec2 {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}
impl Vec2 {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y)
    }
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y)
    }
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }
    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn normalized(self) -> Self {
        let l = self.length();
        if l <= 1e-6 {
            Self::default()
        } else {
            self.mul(1.0 / l)
        }
    }
    pub fn rotate(self, a: f32) -> Self {
        let (s, c) = a.to_radians().sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}
#[derive(Debug, Clone, Deserialize)]
pub struct Bone {
    pub id: String,
    #[serde(default)]
    pub layer: i32,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub length: f32,
    #[serde(default)]
    pub position: Vec2,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default = "one")]
    pub scale: f32,
}
fn one() -> f32 {
    1.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct BoneKey {
    pub time: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub position: Option<Vec2>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct BoneTrack {
    pub bone: String,
    pub keyframes: Vec<BoneKey>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct CharacterClip {
    pub id: String,
    pub duration: f32,
    #[serde(default)]
    pub tracks: Vec<BoneTrack>,
    #[serde(default)]
    pub looped: bool,
    #[serde(default)]
    pub expression: Option<String>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct StateTransition {
    pub to: String,
    #[serde(default)]
    pub trigger: Option<String>,
    #[serde(default)]
    pub duration: f32,
    #[serde(default)]
    pub at: Option<f32>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct CharacterState {
    pub id: String,
    pub clip: String,
    #[serde(default)]
    pub transitions: Vec<StateTransition>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct SkinWeight {
    pub bone: String,
    #[serde(default = "one")]
    pub weight: f32,
}
#[derive(Debug, Clone, Deserialize)]
pub struct SkinnedVertex {
    pub position: Vec2,
    #[serde(default)]
    pub weights: Vec<SkinWeight>,
    /// Optional source-texture coordinate (pixels) for textured mesh art.
    #[serde(default)]
    pub uv: Option<[f64; 2]>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct SkinnedMesh {
    pub id: String,
    #[serde(default)]
    pub vertices: Vec<SkinnedVertex>,
    #[serde(default)]
    pub triangles: Vec<[usize; 3]>,
    #[serde(default = "default_color")]
    pub color: [u8; 4],
    /// Optional texture image (rig-relative path). Vertices with `uv` map
    /// into it, so a skinned mesh can draw real character art.
    #[serde(default)]
    pub texture: Option<String>,
    /// Draw order within the rig (lower draws first).
    #[serde(default)]
    pub layer: i32,
    /// Optional per-vertex expression-driven offsets, so facial channels
    /// (`mouth_open`, `blink`, …) can deform the mesh directly.
    #[serde(default)]
    pub deform: Vec<MeshDeform>,
}
/// A named deformation driven by a character expression/viseme channel.
///
/// `channel` is looked up in the pose's expression map (values `0..=1` by
/// convention). Each `offsets` entry is `[vertex_index, dx, dy]`.
#[derive(Debug, Clone, Deserialize)]
pub struct MeshDeform {
    pub channel: String,
    #[serde(default)]
    pub offsets: Vec<[f64; 3]>,
}
fn default_color() -> [u8; 4] {
    [240, 180, 120, 255]
}
#[derive(Debug, Clone, Deserialize)]
pub struct SpriteAnimation {
    pub frames: Vec<u32>,
    #[serde(default = "default_fps")]
    pub fps: f32,
    #[serde(default)]
    pub looped: bool,
}
fn default_fps() -> f32 {
    12.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct SpriteAtlas {
    pub src: String,
    pub frame_width: u32,
    pub frame_height: u32,
    pub columns: u32,
    #[serde(default)]
    pub animations: BTreeMap<String, SpriteAnimation>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct IkConstraint {
    pub id: String,
    pub root: String,
    pub mid: String,
    pub end: String,
    #[serde(default)]
    pub target: Vec2,
    #[serde(default = "default_true")]
    pub enabled: bool,
}
fn default_true() -> bool {
    true
}
#[derive(Debug, Clone, Deserialize)]
pub struct CharacterRig {
    pub id: String,
    pub bones: Vec<Bone>,
    #[serde(default)]
    pub clips: Vec<CharacterClip>,
    #[serde(default)]
    pub ik: Vec<IkConstraint>,
    #[serde(default)]
    pub states: Vec<CharacterState>,
    #[serde(default)]
    pub meshes: Vec<SkinnedMesh>,
    #[serde(default)]
    pub sprite: Option<SpriteAtlas>,
    #[serde(default)]
    pub expressions: BTreeMap<String, BTreeMap<String, f32>>,
    #[serde(default)]
    pub visemes: BTreeMap<String, BTreeMap<String, f32>>,
    /// Draw the rig's bone skeleton over the art (rig authoring aid).
    #[serde(default)]
    pub debug_bones: bool,
}
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct FollowConstraint {
    pub target: Vec2,
    #[serde(default = "default_follow_stiffness")]
    pub stiffness: f32,
}
fn default_follow_stiffness() -> f32 {
    2.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct LookAtConstraint {
    pub target: Vec2,
    #[serde(default)]
    pub bone: Option<String>,
}
/// A derived lip-sync track for a character, produced from an audio asset.
#[derive(Debug, Clone, Deserialize)]
pub struct LipSyncConfig {
    /// Audio source (rig-relative or project-relative path).
    pub src: String,
    /// Frame rate to sample the track at (defaults to 30).
    #[serde(default = "default_lipsync_fps")]
    pub fps: f64,
    /// Maximum duration to analyse in seconds (0 = full file).
    #[serde(default)]
    pub duration_seconds: f64,
    /// Offset applied to the animation clock before sampling.
    #[serde(default)]
    pub offset_seconds: f64,
    /// Overall strength multiplier for the derived channels.
    #[serde(default = "one")]
    pub gain: f32,
}
fn default_lipsync_fps() -> f64 {
    30.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct CharacterInstance {
    pub id: String,
    pub rig: String,
    #[serde(default)]
    pub position: Vec2,
    #[serde(default = "one")]
    pub scale: f32,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub clip: Option<String>,
    #[serde(default)]
    pub sprite_animation: Option<String>,
    #[serde(default)]
    pub expression: Option<String>,
    #[serde(default)]
    pub viseme: Option<String>,
    /// Drive facial channels from an audio track automatically.
    #[serde(default)]
    pub lip_sync: Option<LipSyncConfig>,
    #[serde(default)]
    pub start_time: f32,
    #[serde(default)]
    pub trigger: Option<String>,
    #[serde(default)]
    pub blend_from: Option<String>,
    #[serde(default)]
    pub blend_to: Option<String>,
    #[serde(default)]
    pub blend: Option<f32>,
    #[serde(default)]
    pub controller: Option<CharacterController>,
    #[serde(default)]
    pub input: Option<ControllerInput>,
    #[serde(default)]
    pub jump_at: Option<f32>,
    #[serde(default)]
    pub ik_targets: BTreeMap<String, Vec2>,
    #[serde(default)]
    pub follow: Option<FollowConstraint>,
    #[serde(default)]
    pub look_at: Option<LookAtConstraint>,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharacterLibrary {
    #[serde(default)]
    pub rigs: Vec<CharacterRig>,
    #[serde(default)]
    pub characters: Vec<CharacterInstance>,
    /// Base directory used to resolve `lip_sync.src` and mesh textures.
    /// Set by the compiler; defaults to the process working directory.
    #[serde(skip)]
    pub base_dir: Option<std::path::PathBuf>,
    /// Lazily derived lip-sync tracks, keyed by instance id.
    #[serde(skip)]
    pub lip_sync_tracks:
        std::sync::Arc<std::sync::Mutex<BTreeMap<String, crate::lipsync::LipSyncTrack>>>,
}

impl CharacterLibrary {
    /// Resolve (and cache) the lip-sync track for `instance`, if configured.
    fn lip_sync_track(&self, instance: &CharacterInstance) -> Option<crate::lipsync::LipSyncTrack> {
        let config = instance.lip_sync.as_ref()?;
        {
            let guard = self.lip_sync_tracks.lock().ok()?;
            if let Some(track) = guard.get(&instance.id) {
                return Some(track.clone());
            }
        }
        let path = match &self.base_dir {
            Some(base) => base.join(&config.src),
            None => std::path::PathBuf::from(&config.src),
        };
        // `duration_seconds: 0` means "use the whole file", so probe the real
        // length rather than asking for a zero-length track (which yields an
        // empty result and silently disables lip-sync).
        let duration = if config.duration_seconds > 0.0 {
            config.duration_seconds
        } else {
            crate::lipsync::probe_duration(&path).unwrap_or(0.0)
        };
        if duration <= 0.0 {
            return None;
        }
        let track = crate::lipsync::analyze_file(&path, config.fps, duration).unwrap_or_default();
        if let Ok(mut guard) = self.lip_sync_tracks.lock() {
            guard.insert(instance.id.clone(), track.clone());
        }
        Some(track)
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldBone {
    pub position: Vec2,
    pub rotation: f32,
    pub length: f32,
    pub scale: f32,
}
#[derive(Debug, Clone)]
pub struct CharacterPose {
    pub bones: BTreeMap<String, WorldBone>,
    pub expression: BTreeMap<String, f32>,
}

impl CharacterRig {
    pub fn validate(&self) -> Result<(), String> {
        if self.bones.len() > 2048 || self.clips.len() > 512 || self.meshes.len() > 128 {
            return Err(format!("rig '{}' exceeds configured asset limits", self.id));
        }
        let mut ids = HashSet::new();
        for b in &self.bones {
            if b.id.trim().is_empty() || !ids.insert(b.id.as_str()) {
                return Err(format!(
                    "rig '{}': bone ids must be unique and non-empty",
                    self.id
                ));
            }
            if !b.length.is_finite()
                || b.length < 0.0
                || !b.rotation.is_finite()
                || !b.scale.is_finite()
                || b.scale <= 0.0
                || !b.position.x.is_finite()
                || !b.position.y.is_finite()
            {
                return Err(format!(
                    "rig '{}': bone '{}' has invalid transform",
                    self.id, b.id
                ));
            }
        }
        for b in &self.bones {
            if let Some(p) = &b.parent {
                if !ids.contains(p.as_str()) {
                    return Err(format!(
                        "rig '{}': bone '{}' references missing parent '{}'",
                        self.id, b.id, p
                    ));
                }
            }
        }
        let mut marks = HashMap::<&str, u8>::new();
        fn visit<'a>(
            id: &'a str,
            bones: &'a [Bone],
            marks: &mut HashMap<&'a str, u8>,
        ) -> Result<(), String> {
            match marks.get(id).copied().unwrap_or(0) {
                1 => return Err(format!("bone hierarchy cycle at '{id}'")),
                2 => return Ok(()),
                _ => {}
            }
            marks.insert(id, 1);
            if let Some(b) = bones.iter().find(|b| b.id == id) {
                if let Some(p) = b.parent.as_deref() {
                    visit(p, bones, marks)?;
                }
            }
            marks.insert(id, 2);
            Ok(())
        }
        for b in &self.bones {
            visit(&b.id, &self.bones, &mut marks)?;
        }
        let clip_ids: HashSet<_> = self.clips.iter().map(|c| c.id.as_str()).collect();
        if clip_ids.len() != self.clips.len() {
            return Err(format!("rig '{}': duplicate clip id", self.id));
        }
        for c in &self.clips {
            if !c.duration.is_finite() || c.duration <= 0.0 {
                return Err(format!("clip '{}' duration must be positive", c.id));
            }
            for t in &c.tracks {
                if !ids.contains(t.bone.as_str()) {
                    return Err(format!(
                        "clip '{}' references missing bone '{}'",
                        c.id, t.bone
                    ));
                }
                let mut last = -f32::INFINITY;
                for k in &t.keyframes {
                    if !k.time.is_finite()
                        || k.time < last
                        || k.time < 0.0
                        || k.time > c.duration
                        || !k.rotation.is_finite()
                        || k.position
                            .map(|p| !p.x.is_finite() || !p.y.is_finite())
                            .unwrap_or(false)
                    {
                        return Err(format!(
                            "clip '{}' has invalid or unordered keyframes",
                            c.id
                        ));
                    }
                    last = k.time;
                }
            }
        }
        let state_ids: HashSet<_> = self.states.iter().map(|s| s.id.as_str()).collect();
        if state_ids.len() != self.states.len() {
            return Err(format!("rig '{}': duplicate state id", self.id));
        }
        for s in &self.states {
            if !clip_ids.contains(s.clip.as_str()) {
                return Err(format!(
                    "state '{}' references missing clip '{}'",
                    s.id, s.clip
                ));
            }
            for tr in &s.transitions {
                if !self.states.iter().any(|x| x.id == tr.to) {
                    return Err(format!(
                        "state '{}' transitions to missing state '{}'",
                        s.id, tr.to
                    ));
                }
                if !tr.duration.is_finite()
                    || tr.duration < 0.0
                    || tr.at.map(|v| !v.is_finite() || v < 0.0).unwrap_or(false)
                {
                    return Err(format!("state '{}' has invalid transition timing", s.id));
                }
            }
        }
        let mut ik_ids = HashSet::new();
        for constraint in &self.ik {
            if !ik_ids.insert(constraint.id.as_str()) {
                return Err(format!("duplicate IK constraint id '{}'", constraint.id));
            }
            for id in [&constraint.root, &constraint.mid, &constraint.end] {
                if !ids.contains(id.as_str()) {
                    return Err(format!(
                        "IK constraint '{}' references missing bone '{}'",
                        constraint.id, id
                    ));
                }
            }
            if constraint.root == constraint.mid
                || constraint.mid == constraint.end
                || constraint.root == constraint.end
            {
                return Err(format!(
                    "IK constraint '{}' requires three distinct bones",
                    constraint.id
                ));
            }
            if !constraint.target.x.is_finite() || !constraint.target.y.is_finite() {
                return Err(format!(
                    "IK constraint '{}' target must be finite",
                    constraint.id
                ));
            }
        }
        for m in &self.meshes {
            if m.vertices.len() > 100_000 || m.triangles.len() > 200_000 {
                return Err(format!("mesh '{}' exceeds vertex/triangle limits", m.id));
            }
            for v in &m.vertices {
                if !v.position.x.is_finite() || !v.position.y.is_finite() {
                    return Err(format!("mesh '{}' has non-finite vertex position", m.id));
                }
                let sum: f32 = v.weights.iter().map(|w| w.weight.max(0.0)).sum();
                if !v.weights.is_empty() && sum <= 1e-6 {
                    return Err(format!("mesh '{}' has zero total skin weight", m.id));
                }
                for w in &v.weights {
                    if !w.weight.is_finite() || w.weight < 0.0 {
                        return Err(format!("mesh '{}' has invalid skin weight", m.id));
                    }
                    if !ids.contains(w.bone.as_str()) {
                        return Err(format!(
                            "mesh '{}' references missing bone '{}'",
                            m.id, w.bone
                        ));
                    }
                }
            }
            for tri in &m.triangles {
                if tri.iter().any(|i| *i >= m.vertices.len()) {
                    return Err(format!("mesh '{}' triangle index out of range", m.id));
                }
            }
        }
        Ok(())
    }
    pub fn evaluate(
        &self,
        instance: &CharacterInstance,
        time: f32,
    ) -> Result<CharacterPose, String> {
        self.evaluate_with_lipsync(instance, time, None)
    }

    /// Evaluate a pose, optionally overriding facial channels with an
    /// automatically derived lip-sync track.
    pub fn evaluate_with_lipsync(
        &self,
        instance: &CharacterInstance,
        time: f32,
        lip_sync: Option<&crate::lipsync::LipSyncTrack>,
    ) -> Result<CharacterPose, String> {
        self.validate()?;
        let local_time = (time - instance.start_time).max(0.0);
        let mut state_clip = instance.clip.clone();
        let mut clip_time = local_time;
        let mut state_blend: Option<(String, f32, String, f32, f32)> = None;

        if state_clip.is_none() {
            if let Some(state_id) = &instance.state {
                if let Some(mut current) = self.states.iter().find(|state| &state.id == state_id) {
                    let mut entered_at = 0.0f32;
                    for _ in 0..self.states.len() {
                        let elapsed = (local_time - entered_at).max(0.0);
                        let transition = current.transitions.iter().find(|transition| {
                            (transition.trigger.is_some()
                                && transition.trigger.as_ref() == instance.trigger.as_ref())
                                || transition.at.map(|at| elapsed >= at).unwrap_or(false)
                        });
                        let Some(transition) = transition else {
                            break;
                        };
                        let Some(next) = self.states.iter().find(|state| state.id == transition.to)
                        else {
                            break;
                        };
                        let from_clip = current.clip.clone();
                        let from_time = elapsed;
                        let triggered = transition.trigger.is_some()
                            && transition.trigger.as_ref() == instance.trigger.as_ref();
                        let transition_start = if triggered {
                            local_time
                        } else {
                            entered_at + transition.at.unwrap_or(elapsed)
                        };
                        entered_at = transition_start;
                        let to_time = (local_time - entered_at).max(0.0);
                        state_blend = Some((
                            from_clip,
                            from_time,
                            next.clip.clone(),
                            to_time,
                            blend_weight(to_time, transition.duration),
                        ));
                        current = next;
                        if triggered {
                            break;
                        }
                    }
                    state_clip = Some(current.clip.clone());
                    clip_time = (local_time - entered_at).max(0.0);
                }
            }
        }

        let clip = state_clip
            .as_deref()
            .and_then(|id| self.clips.iter().find(|clip| clip.id == id));
        let mut locals: HashMap<String, (Vec2, f32)> = self
            .bones
            .iter()
            .map(|bone| (bone.id.clone(), (bone.position, bone.rotation)))
            .collect();
        if let Some(clip) = clip {
            locals = evaluate_clip_locals(clip, &self.bones, clip_time);
        }

        if let Some((from, from_time, to, to_time, weight)) = state_blend {
            if let (Some(from_clip), Some(to_clip)) = (
                self.clips.iter().find(|clip| clip.id == from),
                self.clips.iter().find(|clip| clip.id == to),
            ) {
                let from_pose = evaluate_clip_locals(from_clip, &self.bones, from_time);
                let to_pose = evaluate_clip_locals(to_clip, &self.bones, to_time);
                for bone in &self.bones {
                    let a = from_pose
                        .get(&bone.id)
                        .copied()
                        .unwrap_or((bone.position, bone.rotation));
                    let b = to_pose
                        .get(&bone.id)
                        .copied()
                        .unwrap_or((bone.position, bone.rotation));
                    let w = weight.clamp(0.0, 1.0);
                    locals.insert(
                        bone.id.clone(),
                        (
                            Vec2::new(a.0.x + (b.0.x - a.0.x) * w, a.0.y + (b.0.y - a.0.y) * w),
                            a.1 + (b.1 - a.1) * w,
                        ),
                    );
                }
            }
        }

        if let (Some(from), Some(to), Some(weight)) =
            (&instance.blend_from, &instance.blend_to, instance.blend)
        {
            if let (Some(a_clip), Some(b_clip)) = (
                self.clips.iter().find(|clip| &clip.id == from),
                self.clips.iter().find(|clip| &clip.id == to),
            ) {
                let a_pose = evaluate_clip_locals(a_clip, &self.bones, local_time);
                let b_pose = evaluate_clip_locals(b_clip, &self.bones, local_time);
                let w = weight.clamp(0.0, 1.0);
                for bone in &self.bones {
                    let a = a_pose
                        .get(&bone.id)
                        .copied()
                        .unwrap_or((bone.position, bone.rotation));
                    let b = b_pose
                        .get(&bone.id)
                        .copied()
                        .unwrap_or((bone.position, bone.rotation));
                    locals.insert(
                        bone.id.clone(),
                        (
                            Vec2::new(a.0.x + (b.0.x - a.0.x) * w, a.0.y + (b.0.y - a.0.y) * w),
                            a.1 + (b.1 - a.1) * w,
                        ),
                    );
                }
            }
        }

        let mut world: BTreeMap<String, WorldBone> = BTreeMap::new();
        let mut pending: HashSet<&str> = self.bones.iter().map(|bone| bone.id.as_str()).collect();
        while !pending.is_empty() {
            let before = pending.len();
            let ready: Vec<_> = pending
                .iter()
                .copied()
                .filter(|id| {
                    self.bones
                        .iter()
                        .find(|bone| bone.id == *id)
                        .and_then(|bone| bone.parent.as_deref())
                        .map(|parent| world.contains_key(parent))
                        .unwrap_or(true)
                })
                .collect();
            for id in ready {
                let bone = self.bones.iter().find(|bone| bone.id == id).unwrap();
                let (position, rotation) = locals
                    .get(&bone.id)
                    .copied()
                    .unwrap_or((bone.position, bone.rotation));
                let world_bone =
                    if let Some(parent) = bone.parent.as_deref().and_then(|id| world.get(id)) {
                        WorldBone {
                            position: parent.position.add(
                                position
                                    .rotate(parent.rotation.to_radians())
                                    .mul(parent.scale),
                            ),
                            rotation: parent.rotation + rotation,
                            length: bone.length,
                            scale: parent.scale * bone.scale,
                        }
                    } else {
                        WorldBone {
                            position,
                            rotation,
                            length: bone.length,
                            scale: bone.scale,
                        }
                    };
                world.insert(id.to_string(), world_bone);
                pending.remove(id);
            }
            if pending.len() == before {
                return Err("unable to resolve bone hierarchy".into());
            }
        }

        let mut expression = BTreeMap::new();
        let clip_expression = clip.and_then(|clip| clip.expression.as_ref());
        if let Some(values) = instance
            .expression
            .as_ref()
            .or(clip_expression)
            .and_then(|name| self.expressions.get(name))
        {
            expression.extend(values.clone());
        }
        if let Some(values) = instance
            .viseme
            .as_ref()
            .and_then(|name| self.visemes.get(name))
        {
            for (name, value) in values {
                expression.insert(name.clone(), *value);
            }
        }
        // Automatic lip-sync: derived channels override static expression
        // values so the mouth follows the voice, while any other channel the
        // rig defines (brows, eyes) keeps its authored value.
        if let Some(config) = instance.lip_sync.as_ref() {
            let local = (time - instance.start_time).max(0.0) as f64 + config.offset_seconds;
            if let Some(track) = lip_sync {
                if let Some(frame) = track.sample(local) {
                    let gain = config.gain.max(0.0);
                    expression.insert("energy".to_string(), (frame.energy * gain).clamp(0.0, 4.0));
                    expression.insert(
                        "mouth_open".to_string(),
                        (frame.mouth_open * gain).clamp(0.0, 4.0),
                    );
                    expression.insert(
                        "mouth_wide".to_string(),
                        (frame.mouth_wide * gain).clamp(0.0, 4.0),
                    );
                    expression.insert(
                        "mouth_round".to_string(),
                        (frame.mouth_round * gain).clamp(0.0, 4.0),
                    );
                    // Convenience channels many rigs want for liveliness.
                    expression.insert(
                        "brow_raise".to_string(),
                        (frame.energy * 0.35 * gain).clamp(0.0, 4.0),
                    );
                }
            }
        }
        let mut pose = CharacterPose {
            bones: world,
            expression,
        };
        for constraint in &self.ik {
            if constraint.enabled {
                let target = instance
                    .ik_targets
                    .get(&constraint.id)
                    .copied()
                    .unwrap_or(constraint.target);
                self.solve_two_bone_ik(
                    &mut pose,
                    &constraint.root,
                    &constraint.mid,
                    &constraint.end,
                    target,
                )?;
            }
        }
        if let Some(constraint) = &instance.look_at {
            let bone_id = constraint.bone.as_deref().unwrap_or("root");
            let bone = pose
                .bones
                .get_mut(bone_id)
                .ok_or_else(|| format!("look-at constraint references missing bone '{bone_id}'"))?;
            bone.rotation = look_at(
                crate::physics::Vec2 {
                    x: bone.position.x,
                    y: bone.position.y,
                },
                crate::physics::Vec2 {
                    x: constraint.target.x,
                    y: constraint.target.y,
                },
            );
        }
        Ok(pose)
    }
    pub fn solve_two_bone_ik(
        &self,
        pose: &mut CharacterPose,
        root: &str,
        mid: &str,
        end: &str,
        target: Vec2,
    ) -> Result<(), String> {
        let a = *pose
            .bones
            .get(root)
            .ok_or_else(|| format!("missing root bone '{root}'"))?;
        let b = *pose
            .bones
            .get(mid)
            .ok_or_else(|| format!("missing middle bone '{mid}'"))?;
        let l1 = a.length * a.scale;
        let l2 = b.length * b.scale;
        if l1 <= 1e-5 || l2 <= 1e-5 {
            return Err("IK bone lengths must be positive".into());
        }
        let d = target.sub(a.position);
        let dist = d
            .length()
            .clamp((l1 - l2).abs() + 1e-5, (l1 + l2 - 1e-5).max(1e-5));
        let base = d.y.atan2(d.x);
        let cos = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
        let angle = cos.acos();
        let root_angle = base - angle;
        let cos2 = ((l1 * l1 + l2 * l2 - dist * dist) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
        let elbow = std::f32::consts::PI - cos2.acos();
        if let Some(x) = pose.bones.get_mut(root) {
            x.rotation = root_angle.to_degrees();
        }
        if let Some(x) = pose.bones.get_mut(mid) {
            x.rotation = elbow.to_degrees();
        }
        let mid_pos = a
            .position
            .add(Vec2::new(root_angle.cos() * l1, root_angle.sin() * l1));
        if let Some(x) = pose.bones.get_mut(mid) {
            x.position = mid_pos;
        }
        if let Some(x) = pose.bones.get_mut(end) {
            x.position = mid_pos.add(Vec2::new(
                (root_angle + elbow).cos() * l2,
                (root_angle + elbow).sin() * l2,
            ));
        }
        Ok(())
    }
    pub fn skin_mesh(&self, mesh: &SkinnedMesh, pose: &CharacterPose) -> Vec<Vec2> {
        let mut out: Vec<Vec2> = mesh
            .vertices
            .iter()
            .map(|v| {
                if v.weights.is_empty() {
                    return v.position;
                }
                let mut acc = Vec2::default();
                let mut total = 0.0;
                for w in &v.weights {
                    if let Some(b) = pose.bones.get(&w.bone) {
                        let p = v
                            .position
                            .mul(b.scale)
                            .rotate(b.rotation.to_radians())
                            .add(b.position);
                        let weight = w.weight.max(0.0);
                        acc = acc.add(p.mul(weight));
                        total += weight;
                    }
                }
                if total > 1e-6 {
                    acc.mul(1.0 / total)
                } else {
                    v.position
                }
            })
            .collect();
        // Expression/viseme deformation: additive per-vertex offsets scaled by
        // the channel value, applied after skinning so the art can open a
        // mouth or close an eyelid without re-rigging geometry.
        for deform in &mesh.deform {
            let amount = pose
                .expression
                .get(&deform.channel)
                .copied()
                .unwrap_or(0.0)
                .clamp(-4.0, 4.0);
            if amount == 0.0 {
                continue;
            }
            for entry in &deform.offsets {
                let idx = entry[0];
                if idx < 0.0 || idx >= out.len() as f64 {
                    continue;
                }
                let i = idx as usize;
                out[i] = out[i].add(Vec2::new(
                    (entry[1] as f32) * amount,
                    (entry[2] as f32) * amount,
                ));
            }
        }
        out
    }
}
fn evaluate_clip_locals(
    clip: &CharacterClip,
    bones: &[Bone],
    time: f32,
) -> HashMap<String, (Vec2, f32)> {
    let t = if clip.looped {
        time.rem_euclid(clip.duration)
    } else {
        time.clamp(0.0, clip.duration)
    };
    let mut out: HashMap<String, (Vec2, f32)> = bones
        .iter()
        .map(|b| (b.id.clone(), (b.position, b.rotation)))
        .collect();
    for track in &clip.tracks {
        if let Some(base) = bones.iter().find(|b| b.id == track.bone) {
            let mut v = (base.position, base.rotation);
            if let Some(k) = track.keyframes.first() {
                if t <= k.time {
                    v = (k.position.unwrap_or(base.position), k.rotation);
                } else if let Some(pair) = track
                    .keyframes
                    .windows(2)
                    .find(|p| t >= p[0].time && t <= p[1].time)
                {
                    let u = ((t - pair[0].time) / (pair[1].time - pair[0].time).max(1e-6))
                        .clamp(0.0, 1.0);
                    let a = pair[0].position.unwrap_or(base.position);
                    let b = pair[1].position.unwrap_or(base.position);
                    v = (
                        Vec2::new(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u),
                        pair[0].rotation + (pair[1].rotation - pair[0].rotation) * u,
                    );
                } else if let Some(k) = track.keyframes.last() {
                    v = (k.position.unwrap_or(base.position), k.rotation);
                }
            }
            out.insert(track.bone.clone(), v);
        }
    }
    out
}
pub fn blend_poses(a: &CharacterPose, b: &CharacterPose, weight: f32) -> CharacterPose {
    let w = weight.clamp(0.0, 1.0);
    let mut bones = BTreeMap::new();
    for (id, x) in &a.bones {
        if let Some(y) = b.bones.get(id) {
            bones.insert(
                id.clone(),
                WorldBone {
                    position: Vec2::new(
                        x.position.x + (y.position.x - x.position.x) * w,
                        x.position.y + (y.position.y - x.position.y) * w,
                    ),
                    rotation: x.rotation + (y.rotation - x.rotation) * w,
                    length: x.length + (y.length - x.length) * w,
                    scale: x.scale + (y.scale - x.scale) * w,
                },
            );
        } else {
            bones.insert(id.clone(), *x);
        }
    }
    for (id, y) in &b.bones {
        bones.entry(id.clone()).or_insert(*y);
    }
    let mut expression = a.expression.clone();
    for (k, v) in &b.expression {
        let x = expression.get(k).copied().unwrap_or(0.0);
        expression.insert(k.clone(), x + (v - x) * w);
    }
    CharacterPose { bones, expression }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct ControllerInput {
    pub horizontal: f32,
    pub jump: bool,
}
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ControllerState {
    pub position: Vec2,
    pub velocity: Vec2,
    pub grounded: bool,
}
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct CharacterController {
    pub move_speed: f32,
    pub acceleration: f32,
    pub gravity: f32,
    pub jump_speed: f32,
    pub ground_y: f32,
}
impl CharacterController {
    pub fn step(&self, state: &mut ControllerState, input: ControllerInput, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let target = input.horizontal.clamp(-1.0, 1.0) * self.move_speed;
        let delta =
            (target - state.velocity.x).clamp(-self.acceleration * dt, self.acceleration * dt);
        state.velocity.x += delta;
        if input.jump && state.grounded {
            state.velocity.y = -self.jump_speed;
            state.grounded = false;
        }
        state.velocity.y += self.gravity * dt;
        state.position.x += state.velocity.x * dt;
        state.position.y += state.velocity.y * dt;
        if state.position.y >= self.ground_y {
            state.position.y = self.ground_y;
            state.velocity.y = 0.0;
            state.grounded = true;
        }
    }
}

/// Transfer a source pose onto a destination rig using explicit bone-name mappings.
pub fn retarget_pose(
    source: &CharacterPose,
    mapping: &BTreeMap<String, String>,
) -> BTreeMap<String, WorldBone> {
    let mut out = BTreeMap::new();
    for (src, dst) in mapping {
        if let Some(b) = source.bones.get(src) {
            out.insert(dst.clone(), *b);
        }
    }
    out
}
/// Deterministic cubic smoothstep transition weight.
pub fn blend_weight(elapsed: f32, duration: f32) -> f32 {
    if duration <= 0.0 {
        1.0
    } else {
        let t = (elapsed / duration).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

impl CharacterLibrary {
    pub fn validate(&self) -> Result<(), String> {
        if self.rigs.len() > 256 || self.characters.len() > 1024 {
            return Err("character library exceeds rig/instance limits".into());
        }
        let mut rig_ids = HashSet::new();
        for rig in &self.rigs {
            if !rig_ids.insert(rig.id.as_str()) {
                return Err(format!("duplicate character rig '{}'", rig.id));
            }
            rig.validate()?;
            if let Some(sprite) = &rig.sprite {
                if sprite.columns == 0
                    || sprite.frame_width == 0
                    || sprite.frame_height == 0
                    || sprite.columns > 4096
                    || sprite.frame_width > 8192
                    || sprite.frame_height > 8192
                {
                    return Err(format!(
                        "rig '{}' sprite atlas geometry must be positive",
                        rig.id
                    ));
                }
                for (name, animation) in &sprite.animations {
                    if animation.frames.is_empty()
                        || animation.frames.len() > 100000
                        || animation.frames.iter().any(|frame| *frame > 1_000_000)
                        || !animation.fps.is_finite()
                        || animation.fps <= 0.0
                        || animation.fps > 240.0
                    {
                        return Err(format!(
                            "rig '{}' sprite animation '{}' needs frames and positive fps",
                            rig.id, name
                        ));
                    }
                }
            }
        }

        let mut instance_ids = HashSet::new();
        for instance in &self.characters {
            if !instance_ids.insert(instance.id.as_str()) {
                return Err(format!("duplicate character instance '{}'", instance.id));
            }
            let rig = self
                .rigs
                .iter()
                .find(|rig| rig.id == instance.rig)
                .ok_or_else(|| {
                    format!(
                        "character '{}' references missing rig '{}'",
                        instance.id, instance.rig
                    )
                })?;
            if instance
                .state
                .as_ref()
                .map(|id| !rig.states.iter().any(|state| &state.id == id))
                .unwrap_or(false)
            {
                return Err(format!(
                    "character '{}' references missing state",
                    instance.id
                ));
            }
            if instance
                .clip
                .as_ref()
                .map(|id| !rig.clips.iter().any(|clip| &clip.id == id))
                .unwrap_or(false)
            {
                return Err(format!(
                    "character '{}' references missing clip",
                    instance.id
                ));
            }
            if instance
                .blend_from
                .as_ref()
                .map(|id| !rig.clips.iter().any(|clip| &clip.id == id))
                .unwrap_or(false)
                || instance
                    .blend_to
                    .as_ref()
                    .map(|id| !rig.clips.iter().any(|clip| &clip.id == id))
                    .unwrap_or(false)
                || (instance.blend_from.is_some() != instance.blend_to.is_some())
            {
                return Err(format!(
                    "character '{}' has invalid animation blend references",
                    instance.id
                ));
            }
            if instance
                .sprite_animation
                .as_ref()
                .map(|id| {
                    rig.sprite
                        .as_ref()
                        .and_then(|sprite| sprite.animations.get(id))
                        .is_none()
                })
                .unwrap_or(false)
            {
                return Err(format!(
                    "character '{}' references missing sprite animation",
                    instance.id
                ));
            }
            if instance
                .expression
                .as_ref()
                .map(|id| !rig.expressions.contains_key(id))
                .unwrap_or(false)
            {
                return Err(format!(
                    "character '{}' references missing expression",
                    instance.id
                ));
            }
            if instance
                .viseme
                .as_ref()
                .map(|id| !rig.visemes.contains_key(id))
                .unwrap_or(false)
            {
                return Err(format!(
                    "character '{}' references missing viseme",
                    instance.id
                ));
            }
            for (id, target) in &instance.ik_targets {
                if !rig.ik.iter().any(|constraint| &constraint.id == id)
                    || !target.x.is_finite()
                    || !target.y.is_finite()
                {
                    return Err(format!(
                        "character '{}' has invalid IK target '{}'",
                        instance.id, id
                    ));
                }
            }
            if let Some(controller) = instance.controller {
                if !controller.move_speed.is_finite()
                    || !controller.acceleration.is_finite()
                    || !controller.gravity.is_finite()
                    || !controller.jump_speed.is_finite()
                    || !controller.ground_y.is_finite()
                    || controller.move_speed < 0.0
                    || controller.acceleration < 0.0
                    || controller.jump_speed < 0.0
                {
                    return Err(format!(
                        "character '{}' has invalid controller parameters",
                        instance.id
                    ));
                }
            }
            if instance
                .follow
                .map(|constraint| {
                    !constraint.target.x.is_finite()
                        || !constraint.target.y.is_finite()
                        || !constraint.stiffness.is_finite()
                        || constraint.stiffness < 0.0
                })
                .unwrap_or(false)
                || instance
                    .look_at
                    .as_ref()
                    .map(|constraint| {
                        !constraint.target.x.is_finite()
                            || !constraint.target.y.is_finite()
                            || constraint
                                .bone
                                .as_ref()
                                .map(|id| !rig.bones.iter().any(|bone| &bone.id == id))
                                .unwrap_or(false)
                    })
                    .unwrap_or(false)
                || instance
                    .input
                    .map(|input| !input.horizontal.is_finite())
                    .unwrap_or(false)
                || instance
                    .blend
                    .map(|weight| !weight.is_finite())
                    .unwrap_or(false)
                || !instance.scale.is_finite()
                || instance.scale <= 0.0
                || instance.scale > 100.0
                || !instance.position.x.is_finite()
                || !instance.position.y.is_finite()
                || !instance.start_time.is_finite()
                || instance
                    .jump_at
                    .map(|value| !value.is_finite() || value < 0.0)
                    .unwrap_or(false)
            {
                return Err(format!(
                    "character '{}' has invalid transform or controller input",
                    instance.id
                ));
            }
        }
        Ok(())
    }
    pub fn render(&self, image: &mut RgbaImage, time: f32, base: &Path) -> Result<(), String> {
        self.validate()?;
        for inst in &self.characters {
            let mut origin = inst.position;
            if let Some(constraint) = inst.follow {
                let followed = follow(
                    crate::physics::Vec2 {
                        x: origin.x,
                        y: origin.y,
                    },
                    crate::physics::Vec2 {
                        x: constraint.target.x,
                        y: constraint.target.y,
                    },
                    constraint.stiffness,
                    (time - inst.start_time).max(0.0),
                );
                origin = Vec2 {
                    x: followed.x,
                    y: followed.y,
                };
            }
            if let Some(controller) = inst.controller {
                let dt = 1.0 / 60.0;
                let steps = ((time - inst.start_time).max(0.0) / dt).floor() as u32;
                let mut state = ControllerState {
                    position: Vec2::default(),
                    velocity: Vec2::default(),
                    grounded: true,
                };
                let input = inst.input.unwrap_or_default();
                for step in 0..steps.min(100000) {
                    let jump = inst
                        .jump_at
                        .map(|at| ((step as f32 * dt) - at).abs() < dt * 0.5)
                        .unwrap_or(input.jump);
                    controller.step(
                        &mut state,
                        ControllerInput {
                            horizontal: input.horizontal,
                            jump,
                        },
                        dt,
                    );
                }
                origin = origin.add(state.position);
            }
            let rig = self.rigs.iter().find(|r| r.id == inst.rig).unwrap();
            let lip_sync = self.lip_sync_track(inst);
            let pose = rig.evaluate_with_lipsync(inst, time, lip_sync.as_ref())?;
            if let Some(sprite) = &rig.sprite {
                let anim = inst
                    .sprite_animation
                    .as_deref()
                    .and_then(|id| sprite.animations.get(id));
                if let Some(anim) = anim {
                    if sprite.columns == 0
                        || sprite.frame_width == 0
                        || sprite.frame_height == 0
                        || anim.frames.is_empty()
                        || !anim.fps.is_finite()
                        || anim.fps <= 0.0
                    {
                        return Err(format!(
                            "sprite atlas '{}' has invalid geometry or animation",
                            sprite.src
                        ));
                    }
                    let idx =
                        ((time - inst.start_time).max(0.0) * anim.fps.max(0.001)).floor() as usize;
                    let frame = if anim.looped {
                        anim.frames[idx % anim.frames.len().max(1)]
                    } else {
                        *anim
                            .frames
                            .get(idx.min(anim.frames.len().saturating_sub(1)))
                            .unwrap_or(&0)
                    };
                    let path = base.join(&sprite.src);
                    let sheet = image::open(&path)
                        .map_err(|error| {
                            format!(
                                "character '{}' could not load sprite atlas '{}': {error}",
                                inst.id,
                                path.display()
                            )
                        })?
                        .to_rgba8();
                    let x = (frame % sprite.columns) as u64 * sprite.frame_width as u64;
                    let y = (frame / sprite.columns) as u64 * sprite.frame_height as u64;
                    if x + sprite.frame_width as u64 > sheet.width() as u64
                        || y + sprite.frame_height as u64 > sheet.height() as u64
                    {
                        return Err(format!(
                            "character '{}' sprite frame {} is outside atlas '{}'",
                            inst.id,
                            frame,
                            path.display()
                        ));
                    }
                    let crop = imageops::crop_imm(
                        &sheet,
                        x as u32,
                        y as u32,
                        sprite.frame_width,
                        sprite.frame_height,
                    )
                    .to_image();
                    let w = (sprite.frame_width as f32 * inst.scale).round().max(1.0) as u32;
                    let h = (sprite.frame_height as f32 * inst.scale).round().max(1.0) as u32;
                    let resized = imageops::resize(&crop, w, h, imageops::FilterType::Lanczos3);
                    imageops::overlay(
                        image,
                        &resized,
                        origin.x.round() as i64,
                        origin.y.round() as i64,
                    );
                }
            }
            let mut meshes: Vec<&SkinnedMesh> = rig.meshes.iter().collect();
            meshes.sort_by_key(|mesh| mesh.layer);
            for mesh in meshes {
                let verts = rig.skin_mesh(mesh, &pose);
                let col = [
                    mesh.color[0] as f64 / 255.0,
                    mesh.color[1] as f64 / 255.0,
                    mesh.color[2] as f64 / 255.0,
                    mesh.color[3] as f64 / 255.0,
                ];
                let world: Vec<[f64; 2]> = verts
                    .iter()
                    .map(|v| {
                        [
                            (v.x * inst.scale + origin.x) as f64,
                            (v.y * inst.scale + origin.y) as f64,
                        ]
                    })
                    .collect();
                // A mesh may carry a texture (character art). When it does,
                // map each vertex's `uv` into the texture and draw real
                // textured triangles; otherwise flat-shade each polygon.
                let texture = mesh
                    .texture
                    .as_ref()
                    .and_then(|src| image::open(base.join(src)).ok().map(|i| i.to_rgba8()));
                match texture {
                    Some(tex) => {
                        for tri in &mesh.triangles {
                            let (i0, i1, i2) = (tri[0], tri[1], tri[2]);
                            if i0 >= world.len() || i1 >= world.len() || i2 >= world.len() {
                                continue;
                            }
                            let uvs = [
                                mesh.vertices[i0].uv.unwrap_or([0.0, 0.0]),
                                mesh.vertices[i1].uv.unwrap_or([0.0, 0.0]),
                                mesh.vertices[i2].uv.unwrap_or([0.0, 0.0]),
                            ];
                            crate::graphics::raster::draw_textured_triangle(
                                image,
                                &tex,
                                [world[i0], world[i1], world[i2]],
                                uvs,
                                inst.scale as f64,
                                None,
                            );
                        }
                    }
                    None => {
                        for tri in &mesh.triangles {
                            let (i0, i1, i2) = (tri[0], tri[1], tri[2]);
                            if i0 >= world.len() || i1 >= world.len() || i2 >= world.len() {
                                continue;
                            }
                            crate::graphics::raster::draw_solid_triangle(
                                image,
                                [world[i0], world[i1], world[i2]],
                                col,
                                inst.scale as f64,
                                None,
                            );
                        }
                    }
                }
            }
            if rig.debug_bones || std::env::var("MOTIONRUST_DEBUG_BONES").is_ok() {
                let mut ordered: Vec<_> = rig.bones.iter().collect();
                ordered.sort_by_key(|bone| bone.layer);
                for bone in ordered {
                    if let Some(b) = pose.bones.get(&bone.id) {
                        let end = b.position.add(
                            Vec2::new(b.length * b.scale, 0.0).rotate(b.rotation.to_radians()),
                        );
                        let p0 = (
                            origin.x + b.position.x * inst.scale,
                            origin.y + b.position.y * inst.scale,
                        );
                        let p1 = (origin.x + end.x * inst.scale, origin.y + end.y * inst.scale);
                        imageproc::drawing::draw_line_segment_mut(
                            image,
                            p0,
                            p1,
                            Rgba([245, 220, 170, 255]),
                        );
                        imageproc::drawing::draw_filled_circle_mut(
                            image,
                            (p0.0.round() as i32, p0.1.round() as i32),
                            3,
                            Rgba([255, 190, 90, 255]),
                        );
                    }
                }
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rig() -> CharacterRig {
        CharacterRig {
            id: "r".into(),
            bones: vec![
                Bone {
                    id: "root".into(),
                    layer: 0,
                    parent: None,
                    length: 10.0,
                    position: Vec2::new(2.0, 3.0),
                    rotation: 0.0,
                    scale: 1.0,
                },
                Bone {
                    id: "mid".into(),
                    layer: 0,
                    parent: Some("root".into()),
                    length: 5.0,
                    position: Vec2::new(10.0, 0.0),
                    rotation: 0.0,
                    scale: 1.0,
                },
                Bone {
                    id: "tip".into(),
                    layer: 0,
                    parent: Some("mid".into()),
                    length: 3.0,
                    position: Vec2::new(5.0, 0.0),
                    rotation: 0.0,
                    scale: 1.0,
                },
            ],
            clips: vec![CharacterClip {
                id: "wave".into(),
                duration: 1.0,
                tracks: vec![BoneTrack {
                    bone: "root".into(),
                    keyframes: vec![
                        BoneKey {
                            time: 0.0,
                            rotation: 0.0,
                            position: None,
                        },
                        BoneKey {
                            time: 1.0,
                            rotation: 90.0,
                            position: None,
                        },
                    ],
                }],
                looped: false,
                expression: None,
            }],
            states: vec![],
            meshes: vec![],
            ik: vec![],
            sprite: None,
            expressions: BTreeMap::new(),
            visemes: BTreeMap::new(),
            debug_bones: false,
        }
    }
    #[test]
    fn fk_resolves_parent_child_world_transforms() {
        let r = rig();
        let p = r
            .evaluate(
                &CharacterInstance {
                    id: "c".into(),
                    rig: "r".into(),
                    position: Vec2::default(),
                    scale: 1.0,
                    state: None,
                    clip: None,
                    sprite_animation: None,
                    expression: None,
                    lip_sync: None,
                    viseme: None,
                    start_time: 0.0,
                    trigger: None,
                    blend_from: None,
                    blend_to: None,
                    blend: None,
                    controller: None,
                    input: None,
                    jump_at: None,
                    ik_targets: BTreeMap::new(),
                    follow: None,
                    look_at: None,
                },
                0.0,
            )
            .unwrap();
        assert!((p.bones["tip"].position.x - 17.0).abs() < 1e-4);
        assert!((p.bones["tip"].position.y - 3.0).abs() < 1e-4);
    }
    #[test]
    fn keyframes_evaluate_at_arbitrary_time() {
        let r = rig();
        let p = r
            .evaluate(
                &CharacterInstance {
                    id: "c".into(),
                    rig: "r".into(),
                    position: Vec2::default(),
                    scale: 1.0,
                    state: None,
                    clip: Some("wave".into()),
                    sprite_animation: None,
                    expression: None,
                    lip_sync: None,
                    viseme: None,
                    start_time: 0.0,
                    trigger: None,
                    blend_from: None,
                    blend_to: None,
                    blend: None,
                    controller: None,
                    input: None,
                    jump_at: None,
                    ik_targets: BTreeMap::new(),
                    follow: None,
                    look_at: None,
                },
                0.5,
            )
            .unwrap();
        assert!((p.bones["root"].rotation - 45.0).abs() < 1e-3);
    }
    #[test]
    fn hierarchy_cycles_are_rejected() {
        let mut r = rig();
        r.bones[0].parent = Some("tip".into());
        assert!(r.validate().is_err());
    }
    #[test]
    fn two_bone_ik_reaches_target_within_reach() {
        let r = rig();
        let mut p = r
            .evaluate(
                &CharacterInstance {
                    id: "c".into(),
                    rig: "r".into(),
                    position: Vec2::default(),
                    scale: 1.0,
                    state: None,
                    clip: None,
                    sprite_animation: None,
                    expression: None,
                    lip_sync: None,
                    viseme: None,
                    start_time: 0.0,
                    trigger: None,
                    blend_from: None,
                    blend_to: None,
                    blend: None,
                    controller: None,
                    input: None,
                    jump_at: None,
                    ik_targets: BTreeMap::new(),
                    follow: None,
                    look_at: None,
                },
                0.0,
            )
            .unwrap();
        r.solve_two_bone_ik(&mut p, "root", "mid", "tip", Vec2::new(10.0, 10.0))
            .unwrap();
    }
    #[test]
    fn weighted_mesh_skinning_uses_world_bone_transform() {
        let r = rig();
        let p = r
            .evaluate(
                &CharacterInstance {
                    id: "c".into(),
                    rig: "r".into(),
                    position: Vec2::default(),
                    scale: 1.0,
                    state: None,
                    clip: None,
                    sprite_animation: None,
                    expression: None,
                    lip_sync: None,
                    viseme: None,
                    start_time: 0.0,
                    trigger: None,
                    blend_from: None,
                    blend_to: None,
                    blend: None,
                    controller: None,
                    input: None,
                    jump_at: None,
                    ik_targets: BTreeMap::new(),
                    follow: None,
                    look_at: None,
                },
                0.0,
            )
            .unwrap();
        let mesh = SkinnedMesh {
            id: "m".into(),
            vertices: vec![SkinnedVertex {
                position: Vec2::new(1.0, 0.0),
                weights: vec![SkinWeight {
                    bone: "root".into(),
                    weight: 1.0,
                }],
                uv: None,
            }],
            triangles: vec![],
            color: [255; 4],
            texture: None,
            layer: 0,
            deform: Vec::new(),
        };
        let v = r.skin_mesh(&mesh, &p);
        assert!((v[0].x - 3.0).abs() < 1e-4);
        assert!((v[0].y - 3.0).abs() < 1e-4);
    }
    #[test]
    fn character_look_at_constraint_rotates_selected_bone() {
        let r = rig();
        let i = CharacterInstance {
            id: "c".into(),
            rig: "r".into(),
            position: Vec2::default(),
            scale: 1.0,
            state: None,
            clip: None,
            sprite_animation: None,
            expression: None,
            lip_sync: None,
            viseme: None,
            start_time: 0.0,
            trigger: None,
            blend_from: None,
            blend_to: None,
            blend: None,
            controller: None,
            input: None,
            jump_at: None,
            ik_targets: BTreeMap::new(),
            follow: None,
            look_at: Some(LookAtConstraint {
                target: Vec2 { x: 2.0, y: 13.0 },
                bone: Some("root".into()),
            }),
        };
        let p = r.evaluate(&i, 0.0).unwrap();
        assert!((p.bones["root"].rotation - 90.0).abs() < 1e-4);
    }
    #[test]
    fn state_machine_crossfades_at_state_relative_transition_time() {
        let mut r = rig();
        r.clips.push(CharacterClip {
            id: "idle".into(),
            duration: 1.0,
            tracks: vec![BoneTrack {
                bone: "root".into(),
                keyframes: vec![BoneKey {
                    time: 0.0,
                    rotation: 0.0,
                    position: None,
                }],
            }],
            looped: true,
            expression: None,
        });
        r.clips.push(CharacterClip {
            id: "walk".into(),
            duration: 1.0,
            tracks: vec![BoneTrack {
                bone: "root".into(),
                keyframes: vec![BoneKey {
                    time: 0.0,
                    rotation: 90.0,
                    position: None,
                }],
            }],
            looped: true,
            expression: None,
        });
        r.states = vec![
            CharacterState {
                id: "idle".into(),
                clip: "idle".into(),
                transitions: vec![StateTransition {
                    to: "walk".into(),
                    trigger: None,
                    duration: 0.5,
                    at: Some(0.25),
                }],
            },
            CharacterState {
                id: "walk".into(),
                clip: "walk".into(),
                transitions: vec![],
            },
        ];
        let i = CharacterInstance {
            id: "c".into(),
            rig: "r".into(),
            position: Vec2::default(),
            scale: 1.0,
            state: Some("idle".into()),
            clip: None,
            sprite_animation: None,
            expression: None,
            lip_sync: None,
            viseme: None,
            start_time: 0.0,
            trigger: None,
            blend_from: None,
            blend_to: None,
            blend: None,
            controller: None,
            input: None,
            jump_at: None,
            ik_targets: BTreeMap::new(),
            follow: None,
            look_at: None,
        };
        let p = r.evaluate(&i, 0.5).unwrap();
        assert!((p.bones["root"].rotation - 45.0).abs() < 1e-3);
    }
    #[test]
    fn controller_accelerates_and_jumps() {
        let ctl = CharacterController {
            move_speed: 100.0,
            acceleration: 500.0,
            gravity: 100.0,
            jump_speed: 50.0,
            ground_y: 0.0,
        };
        let mut state = ControllerState {
            position: Vec2::default(),
            velocity: Vec2::default(),
            grounded: true,
        };
        ctl.step(
            &mut state,
            ControllerInput {
                horizontal: 1.0,
                jump: true,
            },
            0.1,
        );
        assert!(state.position.x > 0.0);
        assert!(state.velocity.y < 0.0);
    }
    #[test]
    fn pose_blending_interpolates_bone_angles() {
        let a = CharacterPose {
            bones: BTreeMap::from([(
                "b".into(),
                WorldBone {
                    position: Vec2::default(),
                    rotation: 0.0,
                    length: 1.0,
                    scale: 1.0,
                },
            )]),
            expression: BTreeMap::new(),
        };
        let b = CharacterPose {
            bones: BTreeMap::from([(
                "b".into(),
                WorldBone {
                    position: Vec2::new(10.0, 0.0),
                    rotation: 90.0,
                    length: 1.0,
                    scale: 1.0,
                },
            )]),
            expression: BTreeMap::new(),
        };
        assert!((blend_poses(&a, &b, 0.5).bones["b"].rotation - 45.0).abs() < 1e-4);
    }
    #[test]
    fn retargeting_maps_only_named_bones() {
        let p = CharacterPose {
            bones: BTreeMap::from([(
                "a".into(),
                WorldBone {
                    position: Vec2::default(),
                    rotation: 1.0,
                    length: 2.0,
                    scale: 1.0,
                },
            )]),
            expression: BTreeMap::new(),
        };
        let m = BTreeMap::from([("a".into(), "b".into())]);
        assert!(retarget_pose(&p, &m).contains_key("b"));
    }
}
