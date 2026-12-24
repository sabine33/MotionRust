#![allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::needless_range_loop
)]
//! Deterministic fixed-step 2D physics and procedural motion.
//! Rapier supplies robust rigid-body integration, collision detection and response;
//! particles, flocking, ropes and cloth use deterministic fixed-step solvers.
use rapier2d::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Vec2 {
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
}
impl Default for Vec2 {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0 }
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BodyShape {
    Circle { radius: f32 },
    Box { half_width: f32, half_height: f32 },
}
impl Default for BodyShape {
    fn default() -> Self {
        Self::Circle { radius: 10.0 }
    }
}
#[derive(Deserialize)]
struct CircleShapeFields {
    radius: f32,
}
#[derive(Deserialize)]
struct BoxShapeFields {
    half_width: f32,
    half_height: f32,
}
impl<'de> Deserialize<'de> for BodyShape {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_yaml::Value::deserialize(deserializer)?;
        match value {
            serde_yaml::Value::Mapping(map)=>{
                if map.len()!=1 {return Err(serde::de::Error::custom("shape map must contain exactly one 'box' or 'circle' key"));}
                let (key,fields)=map.into_iter().next().expect("len checked");
                match key.as_str() {
                    Some("circle")=>{let f:CircleShapeFields=serde_yaml::from_value(fields).map_err(serde::de::Error::custom)?;Ok(BodyShape::Circle{radius:f.radius})},
                    Some("box")=>{let f:BoxShapeFields=serde_yaml::from_value(fields).map_err(serde::de::Error::custom)?;Ok(BodyShape::Box{half_width:f.half_width,half_height:f.half_height})},
                    other=>Err(serde::de::Error::custom(format!("unknown shape kind '{}' (expected 'box' or 'circle')",other.unwrap_or("<non-string>")))),
                }
            }
            serde_yaml::Value::Tagged(tagged)=>{
                let name=tagged.tag.to_string().trim_start_matches('!').split('/').next_back().unwrap_or("").to_owned();
                let s=name.as_str();
                match s {
                    "circle"=>{let f:CircleShapeFields=serde_yaml::from_value(tagged.value).map_err(serde::de::Error::custom)?;Ok(BodyShape::Circle{radius:f.radius})},
                    "box"=>{let f:BoxShapeFields=serde_yaml::from_value(tagged.value).map_err(serde::de::Error::custom)?;Ok(BodyShape::Box{half_width:f.half_width,half_height:f.half_height})},
                    other=>Err(serde::de::Error::custom(format!("unknown shape kind '{other}' (expected 'box' or 'circle')"))),
                }
            }
            other=>Err(serde::de::Error::custom(format!("invalid type for shape: expected a map like {{ box: {{ half_width, half_height }} }} or {{ circle: {{ radius }} }}, got {}",shape_kind(&other)))),
        }
    }
}
fn shape_kind(value: &serde_yaml::Value) -> &'static str {
    match value {
        serde_yaml::Value::Null => "null",
        serde_yaml::Value::Bool(_) => "boolean",
        serde_yaml::Value::Number(_) => "number",
        serde_yaml::Value::String(_) => "string",
        serde_yaml::Value::Sequence(_) => "sequence",
        serde_yaml::Value::Mapping(_) => "map",
        serde_yaml::Value::Tagged(_) => "tagged",
    }
}
#[derive(Debug, Clone, Deserialize)]
pub struct RigidBodySpec {
    pub id: String,
    #[serde(default = "default_body_type")]
    pub body_type: String,
    #[serde(default)]
    pub shape: BodyShape,
    #[serde(default)]
    pub position: Vec2,
    #[serde(default)]
    pub velocity: Vec2,
    #[serde(default)]
    pub force: Option<Vec2>,
    #[serde(default)]
    pub impulse: Option<Vec2>,
    #[serde(default = "default_mass")]
    pub mass: f32,
    #[serde(default)]
    pub restitution: f32,
    #[serde(default = "default_friction")]
    pub friction: f32,
    #[serde(default)]
    pub color: [u8; 4],
}
fn default_body_type() -> String {
    "dynamic".into()
}
fn default_mass() -> f32 {
    1.0
}
fn default_friction() -> f32 {
    0.6
}
#[derive(Debug, Clone, Deserialize)]
pub struct SpringSpec {
    pub a: String,
    pub b: String,
    #[serde(default = "default_stiffness")]
    pub stiffness: f32,
    #[serde(default = "default_damping")]
    pub damping: f32,
    #[serde(default)]
    pub rest_length: Option<f32>,
}
fn default_stiffness() -> f32 {
    30.0
}
fn default_damping() -> f32 {
    2.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct JointSpec {
    pub a: String,
    pub b: String,
    #[serde(default = "default_joint_kind")]
    pub kind: String,
    #[serde(default)]
    pub anchor_a: Vec2,
    #[serde(default)]
    pub anchor_b: Vec2,
}
fn default_joint_kind() -> String {
    "revolute".into()
}
#[derive(Debug, Clone, Deserialize)]
pub struct ParticleEmitter {
    pub id: String,
    #[serde(default)]
    pub origin: Vec2,
    #[serde(default = "default_rate")]
    pub rate: f32,
    #[serde(default)]
    pub burst: u32,
    #[serde(default = "default_life")]
    pub lifetime: f32,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub spread_degrees: f32,
    #[serde(default)]
    pub angle_degrees: f32,
    #[serde(default)]
    pub size: f32,
    #[serde(default)]
    pub color: [u8; 4],
    #[serde(default)]
    pub gravity: Vec2,
    #[serde(default)]
    pub wind: Vec2,
    #[serde(default)]
    pub turbulence: f32,
    #[serde(default)]
    pub collision_y: Option<f32>,
    #[serde(default)]
    pub restitution: f32,
}
fn default_rate() -> f32 {
    12.0
}
fn default_life() -> f32 {
    2.0
}
fn default_speed() -> f32 {
    80.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct FlockSpec {
    pub id: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub bounds: [f32; 4],
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default = "default_neighbor")]
    pub neighbor_radius: f32,
    #[serde(default = "default_weight")]
    pub separation: f32,
    #[serde(default = "default_weight")]
    pub alignment: f32,
    #[serde(default = "default_weight")]
    pub cohesion: f32,
    #[serde(default)]
    pub seed: u64,
}
fn default_neighbor() -> f32 {
    60.0
}
fn default_weight() -> f32 {
    1.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct RopeSpec {
    pub id: String,
    #[serde(default)]
    pub points: Vec<Vec2>,
    #[serde(default = "default_iterations")]
    pub iterations: u32,
    #[serde(default = "default_rope_stiffness")]
    pub stiffness: f32,
}
fn default_rope_stiffness() -> f32 {
    0.96
}
fn default_iterations() -> u32 {
    8
}
#[derive(Debug, Clone, Deserialize)]
pub struct ClothSpec {
    pub id: String,
    #[serde(default)]
    pub origin: Vec2,
    #[serde(default)]
    pub columns: u32,
    #[serde(default)]
    pub rows: u32,
    #[serde(default = "default_spacing")]
    pub spacing: f32,
    #[serde(default = "default_iterations")]
    pub iterations: u32,
    #[serde(default)]
    pub pinned: Vec<[u32; 2]>,
}
fn default_spacing() -> f32 {
    12.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct NoiseField {
    pub id: String,
    #[serde(default = "default_noise_scale")]
    pub scale: f32,
    #[serde(default = "default_noise_strength")]
    pub strength: f32,
    #[serde(default)]
    pub speed: f32,
    #[serde(default)]
    pub seed: u64,
}
fn default_noise_scale() -> f32 {
    0.025
}
fn default_noise_strength() -> f32 {
    1.0
}
#[derive(Debug, Clone, Deserialize)]
pub struct PhysicsScene {
    #[serde(default = "default_dt")]
    pub fixed_dt: f32,
    #[serde(default = "default_substeps")]
    pub substeps: u32,
    #[serde(default)]
    pub gravity: Vec2,
    #[serde(default)]
    pub wind: Vec2,
    #[serde(default)]
    pub turbulence: f32,
    #[serde(default)]
    pub seed: u64,
    #[serde(default = "default_checkpoint")]
    pub checkpoint_interval: u32,
    #[serde(default)]
    pub bodies: Vec<RigidBodySpec>,
    #[serde(default)]
    pub joints: Vec<JointSpec>,
    #[serde(default)]
    pub springs: Vec<SpringSpec>,
    #[serde(default)]
    pub emitters: Vec<ParticleEmitter>,
    #[serde(default)]
    pub flocks: Vec<FlockSpec>,
    #[serde(default)]
    pub ropes: Vec<RopeSpec>,
    #[serde(default)]
    pub cloths: Vec<ClothSpec>,
    #[serde(default)]
    pub paths: Vec<ProceduralPath>,
    #[serde(default)]
    pub noise_fields: Vec<NoiseField>,
}
fn default_dt() -> f32 {
    1.0 / 60.0
}
fn default_substeps() -> u32 {
    1
}
fn default_checkpoint() -> u32 {
    30
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub position: Vec2,
    pub velocity: Vec2,
    pub acceleration: Vec2,
    pub noise_seed: u64,
    pub age: f32,
    pub lifetime: f32,
    pub size: f32,
    pub color: [u8; 4],
    pub collision_y: Option<f32>,
    pub restitution: f32,
    pub wind: Vec2,
    pub turbulence: f32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct SimBody {
    pub id: String,
    pub position: Vec2,
    pub rotation: f32,
    pub velocity: Vec2,
    pub angular_velocity: f32,
    pub color: [u8; 4],
    pub shape: BodyShape,
}
#[derive(Debug, Clone, Default)]
pub struct PhysicsSnapshot {
    pub frame: u64,
    pub bodies: Vec<SimBody>,
    pub particles: Vec<Particle>,
    pub flocks: BTreeMap<String, Vec<Vec2>>,
    pub ropes: BTreeMap<String, Vec<Vec2>>,
    pub cloths: BTreeMap<String, Vec<Vec2>>,
    pub paths: BTreeMap<String, Vec<Vec2>>,
    checkpoint: Option<Arc<PhysicsCheckpoint>>,
}
#[derive(Debug, Clone)]
struct MassPoint {
    p: Vec2,
    prev: Vec2,
    inv_mass: f32,
}
type RopeRuntime = (Vec<MassPoint>, Vec<(usize, usize, f32)>, u32, f32);
type ClothRuntime = (Vec<MassPoint>, Vec<(usize, usize, f32)>, u32, u32, u32);
#[derive(Debug, Clone)]
pub struct PhysicsCheckpoint {
    step: u64,
    rng: u64,
    emission_acc: Vec<f32>,
    bodies: Vec<SimBody>,
    particles: Vec<Particle>,
    ropes: BTreeMap<String, RopeRuntime>,
    cloths: BTreeMap<String, ClothRuntime>,
    flock_positions: BTreeMap<String, Vec<Vec2>>,
    flock_velocities: BTreeMap<String, Vec<Vec2>>,
}
impl PhysicsCheckpoint {
    pub fn simulation_step(&self) -> u64 {
        self.step
    }
    pub fn body_count(&self) -> usize {
        self.bodies.len()
    }
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }
}
fn add(a: Vec2, b: Vec2) -> Vec2 {
    Vec2 {
        x: a.x + b.x,
        y: a.y + b.y,
    }
}
fn sub(a: Vec2, b: Vec2) -> Vec2 {
    Vec2 {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}
fn mul(a: Vec2, s: f32) -> Vec2 {
    Vec2 {
        x: a.x * s,
        y: a.y * s,
    }
}
fn len(a: Vec2) -> f32 {
    (a.x * a.x + a.y * a.y).sqrt()
}
fn norm(a: Vec2) -> Vec2 {
    let l = len(a);
    if l < 1e-6 {
        Vec2::default()
    } else {
        mul(a, 1.0 / l)
    }
}
fn rotate_vec(v: Vec2, degrees: f32) -> Vec2 {
    let angle = degrees.to_radians();
    let (s, c) = angle.sin_cos();
    Vec2 {
        x: v.x * c - v.y * s,
        y: v.x * s + v.y * c,
    }
}
fn rand01(s: &mut u64) -> f32 {
    *s ^= *s >> 12;
    *s ^= *s << 25;
    *s ^= *s >> 27;
    ((*s).wrapping_mul(0x2545F4914F6CDD1D) >> 40) as f32 / (1u32 << 24) as f32
}
impl PhysicsScene {
    pub fn validate(&self) -> Result<(), String> {
        if !self.gravity.x.is_finite()
            || !self.gravity.y.is_finite()
            || !self.wind.x.is_finite()
            || !self.wind.y.is_finite()
            || !self.turbulence.is_finite()
        {
            return Err("physics fields must be finite".into());
        }
        if !self.fixed_dt.is_finite() || self.fixed_dt <= 0.0 || self.fixed_dt > 0.1 {
            return Err("physics.fixed_dt must be in (0, 0.1]".into());
        }
        if self.bodies.len() > 2000
            || self.emitters.len() > 64
            || self.flocks.len() > 32
            || self.ropes.len() > 64
            || self.cloths.len() > 16
            || self.paths.len() > 256
            || self.noise_fields.len() > 32
        {
            return Err("physics scene exceeds configured object-count limits".into());
        }
        if self.substeps == 0 || self.substeps > 32 {
            return Err("physics.substeps must be 1..=32".into());
        }
        let mut ids = std::collections::HashSet::new();
        for b in &self.bodies {
            if !ids.insert(b.id.as_str()) {
                return Err(format!("duplicate physics body '{}'", b.id));
            }
            if !b.mass.is_finite()
                || b.mass <= 0.0
                || !b.position.x.is_finite()
                || !b.position.y.is_finite()
                || !b.velocity.x.is_finite()
                || !b.velocity.y.is_finite()
                || !b.restitution.is_finite()
                || !b.friction.is_finite()
                || b.force
                    .map(|v| !v.x.is_finite() || !v.y.is_finite())
                    .unwrap_or(false)
                || b.impulse
                    .map(|v| !v.x.is_finite() || !v.y.is_finite())
                    .unwrap_or(false)
            {
                return Err(format!("body '{}' has invalid mass/position", b.id));
            }
            match b.shape {
                BodyShape::Circle { radius } if !radius.is_finite() || radius <= 0.0 => {
                    return Err(format!("body '{}' radius must be positive", b.id))
                }
                BodyShape::Box {
                    half_width,
                    half_height,
                } if !half_width.is_finite()
                    || !half_height.is_finite()
                    || half_width <= 0.0
                    || half_height <= 0.0 =>
                {
                    return Err(format!("body '{}' box dimensions must be positive", b.id))
                }
                _ => {}
            }
        }
        for j in &self.joints {
            if !ids.contains(j.a.as_str()) || !ids.contains(j.b.as_str()) {
                return Err(format!(
                    "joint references unknown bodies '{}' or '{}'",
                    j.a, j.b
                ));
            }
            if j.a == j.b {
                return Err("joint cannot connect a body to itself".into());
            }
            if !matches!(j.kind.as_str(), "fixed" | "revolute" | "prismatic") {
                return Err(format!("unsupported joint kind '{}'", j.kind));
            }
        }
        for s in &self.springs {
            if !ids.contains(s.a.as_str()) || !ids.contains(s.b.as_str()) {
                return Err(format!(
                    "spring references unknown bodies '{}' or '{}'",
                    s.a, s.b
                ));
            }
            if !s.stiffness.is_finite()
                || s.stiffness < 0.0
                || !s.damping.is_finite()
                || s.damping < 0.0
                || s.rest_length
                    .map(|v| !v.is_finite() || v < 0.0)
                    .unwrap_or(false)
            {
                return Err("spring stiffness and damping must be non-negative".into());
            }
        }
        for r in &self.ropes {
            if r.points.len() < 2
                || r.points.len() > 2048
                || !r.stiffness.is_finite()
                || r.stiffness < 0.0
                || r.stiffness > 1.0
                || r.points
                    .iter()
                    .any(|p| !p.x.is_finite() || !p.y.is_finite())
            {
                return Err(format!(
                    "rope '{}' needs 2..=10000 finite points and stiffness in [0,1]",
                    r.id
                ));
            }
        }
        for c in &self.cloths {
            if c.columns < 2
                || c.rows < 2
                || c.columns > 256
                || c.rows > 256
                || (c.columns as u64) * (c.rows as u64) > 4096
                || c.iterations > 32
                || !c.spacing.is_finite()
                || c.spacing <= 0.0
                || !c.origin.x.is_finite()
                || !c.origin.y.is_finite()
                || c.pinned.iter().any(|p| p[0] >= c.columns || p[1] >= c.rows)
            {
                return Err(format!(
                    "cloth '{}' requires dimensions 2..=256 and positive spacing",
                    c.id
                ));
            }
        }
        for field in &self.noise_fields {
            if !field.scale.is_finite()
                || field.scale <= 0.0
                || !field.strength.is_finite()
                || !field.speed.is_finite()
            {
                return Err(format!("noise field '{}' has invalid parameters", field.id));
            }
        }
        for path in &self.paths {
            if path.points.is_empty()
                || path.points.len() > 10000
                || path.points.iter().any(|p| {
                    !p.time.is_finite() || !p.position.x.is_finite() || !p.position.y.is_finite()
                })
            {
                return Err(format!("procedural path '{}' has invalid points", path.id));
            }
        }
        for f in &self.flocks {
            if f.count > 128
                || !f.speed.is_finite()
                || f.speed < 0.0
                || !f.neighbor_radius.is_finite()
                || f.neighbor_radius <= 0.0
                || f.bounds.iter().any(|v| !v.is_finite())
                || f.bounds[2] <= f.bounds[0]
                || f.bounds[3] <= f.bounds[1]
            {
                return Err(format!(
                    "flock '{}' has invalid bounds or motion parameters",
                    f.id
                ));
            }
        }
        for e in &self.emitters {
            if !e.lifetime.is_finite()
                || e.lifetime <= 0.0
                || !e.rate.is_finite()
                || e.rate < 0.0
                || e.rate > 10000.0
                || !e.speed.is_finite()
                || !e.spread_degrees.is_finite()
                || !e.angle_degrees.is_finite()
                || !e.origin.x.is_finite()
                || !e.origin.y.is_finite()
                || !e.size.is_finite()
                || e.size < 0.0
                || !e.turbulence.is_finite()
                || e.turbulence < 0.0
                || !e.restitution.is_finite()
                || !e.gravity.x.is_finite()
                || !e.gravity.y.is_finite()
                || !e.wind.x.is_finite()
                || !e.wind.y.is_finite()
            {
                return Err(format!(
                    "emitter '{}' has invalid rate/lifetime/force parameters",
                    e.id
                ));
            }
        }
        Ok(())
    }
    pub fn evaluate(&self, time: f64) -> Result<PhysicsSnapshot, String> {
        self.evaluate_internal(time, None)
    }
    fn evaluate_from_checkpoint(
        &self,
        time: f64,
        checkpoint: &PhysicsCheckpoint,
    ) -> Result<PhysicsSnapshot, String> {
        self.evaluate_internal(time, Some(checkpoint))
    }
    fn evaluate_internal(
        &self,
        time: f64,
        checkpoint: Option<&PhysicsCheckpoint>,
    ) -> Result<PhysicsSnapshot, String> {
        self.validate()?;
        if !time.is_finite() || time < 0.0 {
            return Err("simulation time must be finite and non-negative".into());
        }
        let dt = self.fixed_dt / self.substeps as f32;
        let steps = (time / self.fixed_dt as f64 + 1e-5).floor() as u64;
        if steps > 100_000 {
            return Err("simulation exceeds the 10,000,000 fixed-step safety limit".into());
        }
        let mut world = PhysicsWorld::new();
        world.gravity = Vector::new(self.gravity.x, self.gravity.y);
        world.integration_parameters.dt = dt;
        world.integration_parameters.warmstart_coefficient = 0.0;
        world.integration_parameters.warmstart_joints = false;
        let mut handles = HashMap::new();
        for b in &self.bodies {
            let state = checkpoint.and_then(|cp| cp.bodies.iter().find(|x| x.id == b.id));
            let position = state.map(|x| x.position).unwrap_or(b.position);
            let velocity = state.map(|x| x.velocity).unwrap_or(b.velocity);
            let rotation = state.map(|x| x.rotation).unwrap_or(0.0);
            let angular_velocity = state.map(|x| x.angular_velocity).unwrap_or(0.0);
            let builder = match b.body_type.as_str() {
                "fixed" => RigidBodyBuilder::fixed(),
                "kinematic" => RigidBodyBuilder::kinematic_velocity_based()
                    .linvel(Vector::new(velocity.x, velocity.y)),
                _ => RigidBodyBuilder::dynamic().linvel(Vector::new(velocity.x, velocity.y)),
            }
            .translation(Vector::new(position.x, position.y))
            .rotation(rotation)
            .angvel(angular_velocity)
            .can_sleep(false);
            let area = match b.shape {
                BodyShape::Circle { radius } => std::f32::consts::PI * radius * radius,
                BodyShape::Box {
                    half_width,
                    half_height,
                } => 4.0 * half_width * half_height,
            };
            let collider = match b.shape {
                BodyShape::Circle { radius } => ColliderBuilder::ball(radius),
                BodyShape::Box {
                    half_width,
                    half_height,
                } => ColliderBuilder::cuboid(half_width, half_height),
            }
            .density(b.mass / area.max(1e-6))
            .restitution(b.restitution.clamp(0.0, 1.0))
            .friction(b.friction.max(0.0));
            let (h, _) = world.insert(builder, collider);
            if checkpoint.is_none() {
                if let Some(impulse) = b.impulse {
                    world.bodies[h].apply_impulse(Vector::new(impulse.x, impulse.y), true);
                }
            }
            handles.insert(b.id.clone(), h);
        }
        for j in &self.joints {
            let (Some(a), Some(b)) = (handles.get(&j.a), handles.get(&j.b)) else {
                continue;
            };
            let a1 = Vector::new(j.anchor_a.x, j.anchor_a.y);
            let a2 = Vector::new(j.anchor_b.x, j.anchor_b.y);
            match j.kind.as_str() {
                "fixed" => {
                    world.insert_impulse_joint(
                        *a,
                        *b,
                        FixedJointBuilder::new().local_anchor1(a1).local_anchor2(a2),
                    );
                }
                "prismatic" => {
                    world.insert_impulse_joint(
                        *a,
                        *b,
                        PrismaticJointBuilder::new(Vector::new(1.0, 0.0))
                            .local_anchor1(a1)
                            .local_anchor2(a2),
                    );
                }
                _ => {
                    world.insert_impulse_joint(
                        *a,
                        *b,
                        RevoluteJointBuilder::new()
                            .local_anchor1(a1)
                            .local_anchor2(a2),
                    );
                }
            }
        }
        let mut rng = checkpoint.map(|cp| cp.rng).unwrap_or(self.seed.max(1));
        let mut particles = checkpoint
            .map(|cp| cp.particles.clone())
            .unwrap_or_default();
        let mut ropes: BTreeMap<String, RopeRuntime> = BTreeMap::new();
        for r in &self.ropes {
            let pts: Vec<_> = r
                .points
                .iter()
                .map(|p| MassPoint {
                    p: *p,
                    prev: *p,
                    inv_mass: 1.0,
                })
                .collect();
            let cons = pts
                .windows(2)
                .enumerate()
                .map(|(i, p)| (i, i + 1, len(sub(p[1].p, p[0].p))))
                .collect();
            ropes.insert(
                r.id.clone(),
                (
                    pts,
                    cons,
                    r.iterations.clamp(1, 32),
                    r.stiffness.clamp(0.0, 1.0),
                ),
            );
        }
        let mut cloths: BTreeMap<String, ClothRuntime> = BTreeMap::new();
        for c in &self.cloths {
            let cols = c.columns.max(2);
            let rows = c.rows.max(2);
            let mut pts = Vec::new();
            for y in 0..rows {
                for x in 0..cols {
                    let pin = c.pinned.contains(&[x, y]);
                    let p = Vec2 {
                        x: c.origin.x + x as f32 * c.spacing,
                        y: c.origin.y + y as f32 * c.spacing,
                    };
                    pts.push(MassPoint {
                        p,
                        prev: p,
                        inv_mass: if pin { 0.0 } else { 1.0 },
                    });
                }
            }
            let mut cons = Vec::new();
            for y in 0..rows {
                for x in 0..cols {
                    let i = (y * cols + x) as usize;
                    if x + 1 < cols {
                        cons.push((i, i + 1, c.spacing));
                    }
                    if y + 1 < rows {
                        cons.push((i, i + cols as usize, c.spacing));
                    }
                    if x + 1 < cols && y + 1 < rows {
                        cons.push((i, i + cols as usize + 1, c.spacing * 2.0f32.sqrt()));
                    }
                }
            }
            cloths.insert(
                c.id.clone(),
                (pts, cons, cols, rows, c.iterations.clamp(1, 32)),
            );
        }
        let mut flock_positions: BTreeMap<String, Vec<Vec2>> = BTreeMap::new();
        let mut flock_vel: BTreeMap<String, Vec<Vec2>> = BTreeMap::new();
        if checkpoint.is_none() {
            for f in &self.flocks {
                let mut ps = Vec::new();
                let mut vs = Vec::new();
                let mut flock_rng = if f.seed == 0 { rng } else { f.seed };
                for _ in 0..f.count.min(128) {
                    ps.push(Vec2 {
                        x: f.bounds[0] + rand01(&mut flock_rng) * (f.bounds[2] - f.bounds[0]),
                        y: f.bounds[1] + rand01(&mut flock_rng) * (f.bounds[3] - f.bounds[1]),
                    });
                    let a = rand01(&mut flock_rng) * std::f32::consts::TAU;
                    vs.push(Vec2 {
                        x: a.cos() * f.speed,
                        y: a.sin() * f.speed,
                    });
                }
                if f.seed == 0 {
                    rng = flock_rng;
                }
                flock_positions.insert(f.id.clone(), ps);
                flock_vel.insert(f.id.clone(), vs);
            }
        }
        if let Some(cp) = checkpoint {
            ropes = cp.ropes.clone();
            cloths = cp.cloths.clone();
            flock_positions = cp.flock_positions.clone();
            flock_vel = cp.flock_velocities.clone();
        }
        let mut emission_acc = checkpoint
            .map(|cp| cp.emission_acc.clone())
            .unwrap_or_else(|| vec![0.0f32; self.emitters.len()]);
        let start_step = checkpoint.map(|cp| cp.step).unwrap_or(0).min(steps);
        for step in start_step..steps {
            for substep in 0..self.substeps {
                for spec in &self.bodies {
                    if let (Some(handle), Some(force)) = (handles.get(&spec.id), spec.force) {
                        world.bodies[*handle].add_force(Vector::new(force.x, force.y), true);
                    }
                }
                for s in &self.springs {
                    let (Some(ha), Some(hb)) = (handles.get(&s.a), handles.get(&s.b)) else {
                        continue;
                    };
                    let pa = world.bodies[*ha].translation();
                    let pb = world.bodies[*hb].translation();
                    let va = world.bodies[*ha].linvel();
                    let vb = world.bodies[*hb].linvel();
                    let delta = Vector::new(pb.x - pa.x, pb.y - pa.y);
                    let distance = delta.length().max(1e-5);
                    let rest = s.rest_length.unwrap_or_else(|| {
                        let initial_a = self
                            .bodies
                            .iter()
                            .find(|body| body.id == s.a)
                            .map(|body| body.position)
                            .unwrap_or_default();
                        let initial_b = self
                            .bodies
                            .iter()
                            .find(|body| body.id == s.b)
                            .map(|body| body.position)
                            .unwrap_or_default();
                        len(sub(initial_b, initial_a))
                    });
                    let dir = delta / distance;
                    let rel = (vb - va).dot(dir);
                    let force =
                        (s.stiffness * (distance - rest) + s.damping * rel).clamp(-1e5, 1e5);
                    world.bodies[*ha].add_force(dir * force, true);
                    world.bodies[*hb].add_force(-dir * force, true);
                }
                world.step();
                for (i, e) in self.emitters.iter().enumerate() {
                    emission_acc[i] += e.rate * dt;
                    let mut count = emission_acc[i].floor() as u32;
                    emission_acc[i] -= count as f32;
                    if step == 0 {
                        count = count.saturating_add(e.burst);
                    }
                    for _ in 0..count.min(1000) {
                        let a = (e.angle_degrees + (rand01(&mut rng) - 0.5) * e.spread_degrees)
                            .to_radians();
                        if particles.len() < 20_000 {
                            particles.push(Particle {
                                position: e.origin,
                                velocity: Vec2 {
                                    x: a.cos() * e.speed,
                                    y: a.sin() * e.speed,
                                },
                                acceleration: add(e.gravity, self.gravity),
                                noise_seed: rng,
                                age: 0.0,
                                lifetime: e.lifetime,
                                size: e.size,
                                color: e.color,
                                collision_y: e.collision_y,
                                restitution: e.restitution,
                                wind: add(e.wind, self.wind),
                                turbulence: e.turbulence + self.turbulence,
                            });
                        }
                    }
                }
                for p in &mut particles {
                    p.age += dt;
                    let random_noise = Vec2 {
                        x: (rand01(&mut rng) - 0.5) * 2.0,
                        y: (rand01(&mut rng) - 0.5) * 2.0,
                    };
                    let sim_time = (step as f32 * self.fixed_dt) + (substep as f32 * dt);
                    let mut field_noise = Vec2::default();
                    for field in &self.noise_fields {
                        let x = p.position.x * field.scale + sim_time * field.speed;
                        let y = p.position.y * field.scale;
                        field_noise = add(
                            field_noise,
                            mul(
                                Vec2 {
                                    x: value_noise(x, y, field.seed ^ p.noise_seed),
                                    y: value_noise(x + 19.19, y - 7.13, field.seed ^ p.noise_seed),
                                },
                                field.strength,
                            ),
                        );
                    }
                    p.velocity = add(
                        p.velocity,
                        mul(
                            add(
                                add(add(p.acceleration, p.wind), mul(random_noise, p.turbulence)),
                                field_noise,
                            ),
                            dt,
                        ),
                    );
                    p.position = add(p.position, mul(p.velocity, dt));
                    if let Some(floor) = p.collision_y {
                        if p.position.y > floor {
                            p.position.y = floor;
                            p.velocity.y = -p.velocity.y * p.restitution.clamp(0.0, 1.0);
                        }
                    }
                    for body in &self.bodies {
                        if let Some(handle) = handles.get(&body.id) {
                            let pos = world.bodies[*handle].translation();
                            collide_particle(
                                p,
                                body,
                                Vec2 { x: pos.x, y: pos.y },
                                world.bodies[*handle].rotation().angle(),
                            );
                        }
                    }
                }
                particles.retain(|p| p.age < p.lifetime);
                for (pts, cons, iterations, stiffness) in ropes.values_mut() {
                    verlet(pts, dt, add(self.gravity, self.wind), self.substeps);
                    for _ in 0..*iterations {
                        for (a, b, d) in cons.iter() {
                            solve_distance(pts, *a, *b, *d, *stiffness);
                        }
                    }
                }
                for c in cloths.values_mut() {
                    let (pts, cons, _, _, iterations) = c;
                    verlet(pts, dt, self.gravity, self.substeps);
                    for _ in 0..*iterations {
                        for (i, j, d) in cons.iter() {
                            solve_distance(pts, *i, *j, *d, 0.95);
                        }
                    }
                }
                for f in &self.flocks {
                    if let (Some(ps), Some(vs)) =
                        (flock_positions.get_mut(&f.id), flock_vel.get_mut(&f.id))
                    {
                        let old = ps.clone();
                        let oldv = vs.clone();
                        for i in 0..ps.len() {
                            let mut sep = Vec2::default();
                            let mut ali = Vec2::default();
                            let mut coh = Vec2::default();
                            let mut n = 0.0;
                            for j in 0..old.len() {
                                if i == j {
                                    continue;
                                }
                                let d = sub(old[j], old[i]);
                                let dist = len(d);
                                if dist < f.neighbor_radius && dist > 1e-4 {
                                    sep = sub(sep, mul(d, 1.0 / (dist * dist)));
                                    ali = add(ali, oldv[j]);
                                    coh = add(coh, old[j]);
                                    n += 1.0;
                                }
                            }
                            if n > 0.0 {
                                ali = mul(sub(mul(ali, 1.0 / n), oldv[i]), f.alignment);
                                coh = mul(sub(mul(coh, 1.0 / n), old[i]), f.cohesion);
                                sep = mul(sep, f.separation);
                            }
                            let v = add(oldv[i], mul(add(add(sep, ali), coh), dt));
                            let v = mul(norm(v), f.speed);
                            vs[i] = v;
                            ps[i] = add(old[i], mul(v, dt));
                            if ps[i].x < f.bounds[0] {
                                ps[i].x = f.bounds[2];
                            }
                            if ps[i].x > f.bounds[2] {
                                ps[i].x = f.bounds[0];
                            }
                            if ps[i].y < f.bounds[1] {
                                ps[i].y = f.bounds[3];
                            }
                            if ps[i].y > f.bounds[3] {
                                ps[i].y = f.bounds[1];
                            }
                        }
                    }
                }
            }
            let _checkpoint_due =
                self.checkpoint_interval > 0 && (step + 1) % self.checkpoint_interval as u64 == 0;
        }
        let _ = time;
        let mut result = snapshot(
            steps,
            &world,
            &handles,
            &self.bodies,
            &particles,
            &flock_positions,
            &ropes,
            &cloths,
        );
        result.checkpoint = Some(Arc::new(PhysicsCheckpoint {
            step: steps,
            rng,
            emission_acc,
            bodies: result.bodies.clone(),
            particles: particles.clone(),
            ropes: ropes.clone(),
            cloths: cloths.clone(),
            flock_positions: flock_positions.clone(),
            flock_velocities: flock_vel.clone(),
        }));
        result.paths = self
            .paths
            .iter()
            .map(|p| {
                let mut points: Vec<_> = p
                    .points
                    .iter()
                    .map(|k| p.sample(k.time).unwrap_or(k.position))
                    .collect();
                if p.closed && points.len() > 2 {
                    points.push(points[0]);
                }
                (p.id.clone(), points)
            })
            .collect();
        Ok(result)
    }
}

fn hash_lattice(x: i32, y: i32, seed: u64) -> f32 {
    let mut n = seed
        ^ (x as i64 as u64).wrapping_mul(0x9E3779B185EBCA87)
        ^ (y as i64 as u64).wrapping_mul(0xC2B2AE3D27D4EB4F);
    n ^= n >> 30;
    n = n.wrapping_mul(0xBF58476D1CE4E5B9);
    n ^= n >> 27;
    n = n.wrapping_mul(0x94D049BB133111EB);
    n ^= n >> 31;
    (n as u32 as f32) / (u32::MAX as f32) * 2.0 - 1.0
}
fn value_noise(x: f32, y: f32, seed: u64) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = x - x.floor();
    let ty = y - y.floor();
    let smooth = |v: f32| v * v * (3.0 - 2.0 * v);
    let sx = smooth(tx);
    let sy = smooth(ty);
    let a = hash_lattice(x0, y0, seed);
    let b = hash_lattice(x0 + 1, y0, seed);
    let c = hash_lattice(x0, y0 + 1, seed);
    let d = hash_lattice(x0 + 1, y0 + 1, seed);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}
fn collide_particle(p: &mut Particle, body: &RigidBodySpec, center: Vec2, rotation_radians: f32) {
    let radius = p.size.max(0.0);
    let restitution = p.restitution.min(body.restitution).clamp(0.0, 1.0);
    let rotation_degrees = rotation_radians.to_degrees();
    let local_position = rotate_vec(sub(p.position, center), -rotation_degrees);
    let velocity_local = rotate_vec(p.velocity, -rotation_degrees);
    let (normal, penetration) = match body.shape {
        BodyShape::Circle { radius: r } => {
            let delta = local_position;
            let distance = len(delta);
            let overlap = r + radius - distance;
            if overlap > 0.0 {
                (
                    if distance > 1e-5 {
                        mul(delta, 1.0 / distance)
                    } else {
                        Vec2 { x: 0.0, y: -1.0 }
                    },
                    overlap,
                )
            } else {
                return;
            }
        }
        BodyShape::Box {
            half_width,
            half_height,
        } => {
            let nearest = Vec2 {
                x: local_position.x.clamp(-half_width, half_width),
                y: local_position.y.clamp(-half_height, half_height),
            };
            let delta = sub(local_position, nearest);
            let distance = len(delta);
            if distance > 1e-5 {
                let overlap = radius - distance;
                if overlap > 0.0 {
                    (mul(delta, 1.0 / distance), overlap)
                } else {
                    return;
                }
            } else {
                let dx = half_width - local_position.x.abs();
                let dy = half_height - local_position.y.abs();
                if dx < dy {
                    let direction = if velocity_local.x > 1e-5 {
                        -1.0
                    } else if velocity_local.x < -1e-5 {
                        1.0
                    } else if local_position.x < 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    (
                        Vec2 {
                            x: direction,
                            y: 0.0,
                        },
                        radius + dx,
                    )
                } else {
                    let direction = if velocity_local.y > 1e-5 {
                        -1.0
                    } else if velocity_local.y < -1e-5 {
                        1.0
                    } else if local_position.y < 0.0 {
                        -1.0
                    } else {
                        1.0
                    };
                    (
                        Vec2 {
                            x: 0.0,
                            y: direction,
                        },
                        radius + dy,
                    )
                }
            }
        }
    };
    let corrected_local = add(local_position, mul(normal, penetration));
    p.position = add(center, rotate_vec(corrected_local, rotation_degrees));
    let local_velocity = velocity_local;
    let vn = local_velocity.x * normal.x + local_velocity.y * normal.y;
    if vn < 0.0 {
        p.velocity = rotate_vec(
            sub(local_velocity, mul(normal, (1.0 + restitution) * vn)),
            rotation_degrees,
        );
    }
}
fn verlet(points: &mut [MassPoint], dt: f32, g: Vec2, substeps: u32) {
    for p in points {
        if p.inv_mass == 0.0 {
            continue;
        }
        let cur = p.p;
        let vel = sub(p.p, p.prev);
        p.p = add(add(p.p, vel), mul(g, dt * dt));
        p.prev = cur;
    }
    let _ = substeps;
}
fn solve_distance(p: &mut [MassPoint], a: usize, b: usize, rest: f32, stiff: f32) {
    let d = sub(p[b].p, p[a].p);
    let l = len(d).max(1e-6);
    let err = (l - rest) / l * stiff;
    let wa = p[a].inv_mass;
    let wb = p[b].inv_mass;
    let sum = wa + wb;
    if sum <= 0.0 {
        return;
    }
    let corr = mul(d, err);
    p[a].p = add(p[a].p, mul(corr, wa / sum));
    p[b].p = sub(p[b].p, mul(corr, wb / sum));
}
fn snapshot(
    frame: u64,
    w: &PhysicsWorld,
    handles: &HashMap<String, RigidBodyHandle>,
    specs: &[RigidBodySpec],
    particles: &[Particle],
    flocks: &BTreeMap<String, Vec<Vec2>>,
    ropes: &BTreeMap<String, (Vec<MassPoint>, Vec<(usize, usize, f32)>, u32, f32)>,
    cloths: &BTreeMap<String, (Vec<MassPoint>, Vec<(usize, usize, f32)>, u32, u32, u32)>,
) -> PhysicsSnapshot {
    let bodies = specs
        .iter()
        .filter_map(|s| {
            handles.get(&s.id).map(|h| {
                let b = &w.bodies[*h];
                SimBody {
                    id: s.id.clone(),
                    position: Vec2 {
                        x: b.translation().x,
                        y: b.translation().y,
                    },
                    rotation: b.rotation().angle(),
                    velocity: Vec2 {
                        x: b.linvel().x,
                        y: b.linvel().y,
                    },
                    angular_velocity: b.angvel(),
                    color: s.color,
                    shape: s.shape,
                }
            })
        })
        .collect();
    PhysicsSnapshot {
        frame,
        bodies,
        particles: particles.to_vec(),
        flocks: flocks.clone(),
        ropes: ropes
            .iter()
            .map(|(k, (v, _, _, _))| (k.clone(), v.iter().map(|p| p.p).collect()))
            .collect(),
        cloths: cloths
            .iter()
            .map(|(k, (v, _, _, _, _))| (k.clone(), v.iter().map(|p| p.p).collect()))
            .collect(),
        paths: BTreeMap::new(),
        checkpoint: None,
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PathKey {
    pub time: f32,
    pub position: Vec2,
}
#[derive(Debug, Clone, Deserialize)]
pub struct ProceduralPath {
    pub id: String,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub points: Vec<PathKey>,
}
impl ProceduralPath {
    pub fn sample(&self, time: f32) -> Option<Vec2> {
        if self.points.is_empty() {
            return None;
        }
        if self.points.len() == 1 {
            return Some(self.points[0].position);
        }
        let mut keys = self.points.clone();
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        let t = time.clamp(keys[0].time, keys[keys.len() - 1].time);
        let i = keys
            .windows(2)
            .position(|w| t >= w[0].time && t <= w[1].time)
            .unwrap_or(keys.len() - 2);
        let a = keys[i].position;
        let b = keys[i + 1].position;
        let p0 = if i > 0 { keys[i - 1].position } else { a };
        let p3 = keys.get(i + 2).map(|k| k.position).unwrap_or(b);
        let d = (keys[i + 1].time - keys[i].time).max(1e-6);
        let u = ((t - keys[i].time) / d).clamp(0.0, 1.0);
        let u2 = u * u;
        let u3 = u2 * u;
        Some(Vec2 {
            x: 0.5
                * ((2.0 * a.x)
                    + (-p0.x + b.x) * u
                    + (2.0 * p0.x - 5.0 * a.x + 4.0 * b.x - p3.x) * u2
                    + (-p0.x + 3.0 * a.x - 3.0 * b.x + p3.x) * u3),
            y: 0.5
                * ((2.0 * a.y)
                    + (-p0.y + b.y) * u
                    + (2.0 * p0.y - 5.0 * a.y + 4.0 * b.y - p3.y) * u2
                    + (-p0.y + 3.0 * a.y - 3.0 * b.y + p3.y) * u3),
        })
    }
}
pub fn follow(current: Vec2, target: Vec2, stiffness: f32, dt: f32) -> Vec2 {
    let t = (stiffness.max(0.0) * dt.max(0.0)).clamp(0.0, 1.0);
    add(current, mul(sub(target, current), t))
}
pub fn look_at(origin: Vec2, target: Vec2) -> f32 {
    let d = sub(target, origin);
    d.y.atan2(d.x).to_degrees()
}

#[derive(Debug, Default)]
pub struct SimulationCache {
    capacity: usize,
    frames: BTreeMap<u64, PhysicsSnapshot>,
    checkpoints: BTreeMap<u64, Arc<PhysicsCheckpoint>>,
}
impl SimulationCache {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            frames: BTreeMap::new(),
            checkpoints: BTreeMap::new(),
        }
    }
    pub fn evaluate(
        &mut self,
        scene: &PhysicsScene,
        time: f64,
        fps: f64,
    ) -> Result<PhysicsSnapshot, String> {
        if !fps.is_finite() || fps <= 0.0 {
            return Err("fps must be positive".into());
        }
        if !time.is_finite() || time < 0.0 {
            return Err("simulation time must be finite and non-negative".into());
        }
        let frame = (time * fps).round().max(0.0) as u64;
        if let Some(s) = self.frames.get(&frame) {
            return Ok(s.clone());
        }
        let previous = self
            .frames
            .range(..frame)
            .next_back()
            .and_then(|(_, snapshot)| snapshot.checkpoint.as_deref());
        let periodic = self
            .checkpoints
            .range(..=frame)
            .next_back()
            .map(|(_, checkpoint)| checkpoint.as_ref());
        let checkpoint = previous.or(periodic);
        let result = if let Some(checkpoint) = checkpoint {
            scene.evaluate_from_checkpoint(frame as f64 / fps, checkpoint)?
        } else {
            scene.evaluate(frame as f64 / fps)?
        };
        if self.capacity > 0 {
            self.frames.insert(frame, result.clone());
            if scene.checkpoint_interval > 0
                && frame.is_multiple_of(scene.checkpoint_interval as u64)
            {
                if let Some(checkpoint) = &result.checkpoint {
                    self.checkpoints.insert(frame, checkpoint.clone());
                }
                while self.checkpoints.len()
                    > self.capacity / scene.checkpoint_interval.max(1) as usize + 2
                {
                    if let Some(k) = self.checkpoints.keys().next().copied() {
                        self.checkpoints.remove(&k);
                    }
                }
            }
            while self.frames.len() > self.capacity {
                if let Some(k) = self.frames.keys().next().copied() {
                    self.frames.remove(&k);
                }
            }
        }
        Ok(result)
    }
    pub fn len(&self) -> usize {
        self.frames.len()
    }
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
    pub fn checkpoint_count(&self) -> usize {
        self.checkpoints.len()
    }
    pub fn nearest_checkpoint(&self, frame: u64) -> Option<&PhysicsCheckpoint> {
        self.checkpoints
            .range(..=frame)
            .next_back()
            .map(|(_, checkpoint)| checkpoint.as_ref())
    }
    pub fn clear(&mut self) {
        self.frames.clear();
        self.checkpoints.clear();
    }
}

impl PhysicsScene {
    pub fn render(&self, image: &mut image::RgbaImage, time: f64) -> Result<(), String> {
        let mut cache = SimulationCache::with_capacity(1);
        self.render_cached(image, time, 60.0, &mut cache)
    }
    pub fn render_cached(
        &self,
        image: &mut image::RgbaImage,
        time: f64,
        fps: f64,
        cache: &mut SimulationCache,
    ) -> Result<(), String> {
        let snapshot = cache.evaluate(self, time, fps)?;
        for body in &snapshot.bodies {
            let c = image::Rgba(body.color);
            match body.shape {
                BodyShape::Circle { radius } => imageproc::drawing::draw_filled_circle_mut(
                    image,
                    (
                        body.position.x.round() as i32,
                        body.position.y.round() as i32,
                    ),
                    radius.round().max(1.0) as i32,
                    c,
                ),
                BodyShape::Box {
                    half_width,
                    half_height,
                } => imageproc::drawing::draw_filled_rect_mut(
                    image,
                    imageproc::rect::Rect::at(
                        (body.position.x - half_width).round() as i32,
                        (body.position.y - half_height).round() as i32,
                    )
                    .of_size(
                        (half_width * 2.0).round().max(1.0) as u32,
                        (half_height * 2.0).round().max(1.0) as u32,
                    ),
                    c,
                ),
            }
        }
        for p in &snapshot.particles {
            imageproc::drawing::draw_filled_circle_mut(
                image,
                (p.position.x.round() as i32, p.position.y.round() as i32),
                p.size.round().max(1.0) as i32,
                image::Rgba(p.color),
            );
        }
        for pts in snapshot.ropes.values() {
            for w in pts.windows(2) {
                imageproc::drawing::draw_line_segment_mut(
                    image,
                    (w[0].x, w[0].y),
                    (w[1].x, w[1].y),
                    image::Rgba([220, 220, 240, 255]),
                );
            }
        }
        for pts in snapshot.cloths.values() {
            for p in pts {
                imageproc::drawing::draw_filled_circle_mut(
                    image,
                    (p.x.round() as i32, p.y.round() as i32),
                    1,
                    image::Rgba([170, 200, 240, 255]),
                );
            }
        }
        for pts in snapshot.paths.values() {
            for w in pts.windows(2) {
                imageproc::drawing::draw_line_segment_mut(
                    image,
                    (w[0].x, w[0].y),
                    (w[1].x, w[1].y),
                    image::Rgba([90, 210, 180, 255]),
                );
            }
        }
        for pts in snapshot.flocks.values() {
            for p in pts {
                imageproc::drawing::draw_filled_circle_mut(
                    image,
                    (p.x.round() as i32, p.y.round() as i32),
                    2,
                    image::Rgba([180, 230, 255, 255]),
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;
    #[test]
    fn validates_body_ids_and_shapes() {
        let s = PhysicsScene {
            bodies: vec![
                RigidBodySpec {
                    id: "a".into(),
                    body_type: "dynamic".into(),
                    shape: BodyShape::Circle { radius: 5.0 },
                    position: Vec2::default(),
                    velocity: Vec2::default(),
                    force: None,
                    impulse: None,
                    mass: 1.0,
                    restitution: 0.2,
                    friction: 0.5,
                    color: [0; 4],
                },
                RigidBodySpec {
                    id: "a".into(),
                    body_type: "dynamic".into(),
                    shape: BodyShape::Circle { radius: 2.0 },
                    position: Vec2::default(),
                    velocity: Vec2::default(),
                    force: None,
                    impulse: None,
                    mass: 1.0,
                    restitution: 0.2,
                    friction: 0.5,
                    color: [0; 4],
                },
            ],
            ..PhysicsScene::default()
        };
        assert!(s.validate().is_err());
    }
    #[test]
    fn fixed_step_simulation_is_repeatable() {
        let s = PhysicsScene {
            gravity: Vec2 { x: 0.0, y: -9.81 },
            bodies: vec![RigidBodySpec {
                id: "ball".into(),
                body_type: "dynamic".into(),
                shape: BodyShape::Circle { radius: 2.0 },
                position: Vec2 { x: 0.0, y: 100.0 },
                velocity: Vec2::default(),
                force: None,
                impulse: None,
                mass: 1.0,
                restitution: 0.5,
                friction: 0.5,
                color: [255; 4],
            }],
            ..PhysicsScene::default()
        };
        let a = s.evaluate(1.0).unwrap();
        let b = s.evaluate(1.0).unwrap();
        assert_eq!(a.bodies[0].position.x, b.bodies[0].position.x);
        assert_eq!(a.bodies[0].position.y, b.bodies[0].position.y);
    }
    #[test]
    fn particle_emission_uses_seeded_rng() {
        let s = PhysicsScene {
            emitters: vec![ParticleEmitter {
                id: "e".into(),
                origin: Vec2::default(),
                rate: 20.0,
                burst: 5,
                lifetime: 3.0,
                speed: 10.0,
                spread_degrees: 90.0,
                angle_degrees: 0.0,
                size: 3.0,
                color: [255; 4],
                gravity: Vec2::default(),
                wind: Vec2::default(),
                turbulence: 0.0,
                collision_y: None,
                restitution: 0.0,
            }],
            ..PhysicsScene::default()
        };
        assert_eq!(
            s.evaluate(0.5).unwrap().particles,
            s.evaluate(0.5).unwrap().particles
        );
    }
    #[test]
    fn rigid_body_collides_with_static_floor() {
        let s = PhysicsScene {
            gravity: Vec2 { x: 0.0, y: 9.81 },
            bodies: vec![
                RigidBodySpec {
                    id: "floor".into(),
                    body_type: "fixed".into(),
                    shape: BodyShape::Box {
                        half_width: 100.0,
                        half_height: 5.0,
                    },
                    position: Vec2 { x: 0.0, y: 50.0 },
                    velocity: Vec2::default(),
                    force: None,
                    impulse: None,
                    mass: 1.0,
                    restitution: 0.0,
                    friction: 0.8,
                    color: [0; 4],
                },
                RigidBodySpec {
                    id: "ball".into(),
                    body_type: "dynamic".into(),
                    shape: BodyShape::Circle { radius: 5.0 },
                    position: Vec2 { x: 0.0, y: 0.0 },
                    velocity: Vec2::default(),
                    force: None,
                    impulse: None,
                    mass: 1.0,
                    restitution: 0.0,
                    friction: 0.5,
                    color: [255; 4],
                },
            ],
            ..PhysicsScene::default()
        };
        let x = s.evaluate(2.0).unwrap();
        assert!(x.bodies.iter().find(|b| b.id == "ball").unwrap().position.y < 70.0);
    }
    #[test]
    fn catmull_rom_path_interpolates_endpoints() {
        let p = ProceduralPath {
            id: "p".into(),
            closed: false,
            points: vec![
                PathKey {
                    time: 0.0,
                    position: Vec2 { x: 0.0, y: 0.0 },
                },
                PathKey {
                    time: 1.0,
                    position: Vec2 { x: 10.0, y: 0.0 },
                },
            ],
        };
        assert!((p.sample(0.0).unwrap().x - 0.0).abs() < 1e-4);
        assert!((p.sample(1.0).unwrap().x - 10.0).abs() < 1e-4);
    }
    #[test]
    fn look_at_and_follow_are_stable() {
        assert!((look_at(Vec2::default(), Vec2 { x: 0.0, y: 1.0 }) - 90.0).abs() < 1e-4);
        assert!(follow(Vec2::default(), Vec2 { x: 10.0, y: 0.0 }, 2.0, 0.5).x > 0.0);
    }
    #[test]
    fn cache_returns_frame_and_periodic_checkpoint() {
        let s = PhysicsScene {
            checkpoint_interval: 15,
            ..PhysicsScene::default()
        };
        let mut c = SimulationCache::with_capacity(4);
        let a = c.evaluate(&s, 0.5, 30.0).unwrap();
        let b = c.evaluate(&s, 0.5, 30.0).unwrap();
        assert_eq!(a.frame, b.frame);
        assert_eq!(c.len(), 1);
        assert_eq!(c.checkpoint_count(), 1);
        assert_eq!(c.nearest_checkpoint(15).unwrap().step, 30);
    }
    #[test]
    fn rapier_joint_and_spring_constraints_are_constructed() {
        let s = PhysicsScene {
            bodies: vec![
                RigidBodySpec {
                    id: "a".into(),
                    body_type: "dynamic".into(),
                    shape: BodyShape::Circle { radius: 4.0 },
                    position: Vec2 { x: 20.0, y: 20.0 },
                    velocity: Vec2::default(),
                    force: None,
                    impulse: None,
                    mass: 1.0,
                    restitution: 0.1,
                    friction: 0.5,
                    color: [255; 4],
                },
                RigidBodySpec {
                    id: "b".into(),
                    body_type: "dynamic".into(),
                    shape: BodyShape::Circle { radius: 4.0 },
                    position: Vec2 { x: 40.0, y: 20.0 },
                    velocity: Vec2::default(),
                    force: None,
                    impulse: None,
                    mass: 1.0,
                    restitution: 0.1,
                    friction: 0.5,
                    color: [255; 4],
                },
            ],
            joints: vec![JointSpec {
                a: "a".into(),
                b: "b".into(),
                kind: "revolute".into(),
                anchor_a: Vec2::default(),
                anchor_b: Vec2::default(),
            }],
            springs: vec![SpringSpec {
                a: "a".into(),
                b: "b".into(),
                stiffness: 20.0,
                damping: 1.0,
                rest_length: Some(20.0),
            }],
            ..PhysicsScene::default()
        };
        assert_eq!(s.evaluate(0.2).unwrap().bodies.len(), 2);
    }
    #[test]
    fn rope_cloth_flocking_and_paths_produce_snapshots() {
        let s = PhysicsScene {
            ropes: vec![RopeSpec {
                id: "rope".into(),
                points: vec![
                    Vec2 { x: 0.0, y: 0.0 },
                    Vec2 { x: 10.0, y: 0.0 },
                    Vec2 { x: 20.0, y: 0.0 },
                ],
                iterations: 4,
                stiffness: 0.9,
            }],
            cloths: vec![ClothSpec {
                id: "cloth".into(),
                origin: Vec2::default(),
                columns: 3,
                rows: 2,
                spacing: 5.0,
                iterations: 3,
                pinned: vec![[0, 0]],
            }],
            flocks: vec![FlockSpec {
                id: "flock".into(),
                count: 4,
                bounds: [0.0, 0.0, 100.0, 100.0],
                speed: 10.0,
                neighbor_radius: 20.0,
                separation: 1.0,
                alignment: 1.0,
                cohesion: 1.0,
                seed: 42,
            }],
            paths: vec![ProceduralPath {
                id: "path".into(),
                closed: false,
                points: vec![
                    PathKey {
                        time: 0.0,
                        position: Vec2::default(),
                    },
                    PathKey {
                        time: 1.0,
                        position: Vec2 { x: 20.0, y: 10.0 },
                    },
                ],
            }],
            ..PhysicsScene::default()
        };
        let snap = s.evaluate(0.1).unwrap();
        assert_eq!(snap.ropes["rope"].len(), 3);
        assert_eq!(snap.cloths["cloth"].len(), 6);
        assert_eq!(snap.flocks["flock"].len(), 4);
        assert_eq!(snap.paths["path"].len(), 2);
    }

    #[test]
    fn particle_collides_and_bounces_from_rigid_body() {
        let body = RigidBodySpec {
            id: "wall".into(),
            body_type: "fixed".into(),
            shape: BodyShape::Box {
                half_width: 10.0,
                half_height: 10.0,
            },
            position: Vec2::default(),
            velocity: Vec2::default(),
            force: None,
            impulse: None,
            mass: 1.0,
            restitution: 1.0,
            friction: 0.5,
            color: [255; 4],
        };
        let mut particle = Particle {
            position: Vec2 { x: 0.0, y: 0.0 },
            velocity: Vec2 { x: 0.0, y: 10.0 },
            acceleration: Vec2::default(),
            noise_seed: 1,
            age: 0.0,
            lifetime: 1.0,
            size: 2.0,
            color: [255; 4],
            collision_y: None,
            restitution: 1.0,
            wind: Vec2::default(),
            turbulence: 0.0,
        };
        collide_particle(&mut particle, &body, Vec2::default(), 0.0);
        assert!(particle.position.y.abs() > 0.0);
        assert!(particle.velocity.y < 0.0);
    }
    #[test]
    fn noise_fields_are_seeded_and_reproducible() {
        let s = PhysicsScene {
            noise_fields: vec![NoiseField {
                id: "wind_noise".into(),
                scale: 0.02,
                strength: 4.0,
                speed: 0.3,
                seed: 91,
            }],
            emitters: vec![ParticleEmitter {
                id: "smoke".into(),
                origin: Vec2 { x: 10.0, y: 20.0 },
                rate: 15.0,
                burst: 3,
                lifetime: 2.0,
                speed: 8.0,
                spread_degrees: 30.0,
                angle_degrees: -90.0,
                size: 4.0,
                color: [180; 4],
                gravity: Vec2::default(),
                wind: Vec2::default(),
                turbulence: 2.0,
                collision_y: None,
                restitution: 0.0,
            }],
            ..PhysicsScene::default()
        };
        assert_eq!(
            s.evaluate(0.5).unwrap().particles,
            s.evaluate(0.5).unwrap().particles
        );
    }
    #[test]
    fn checkpoint_resume_matches_full_deterministic_replay() {
        let s = PhysicsScene {
            gravity: Vec2 { x: 0.0, y: 40.0 },
            checkpoint_interval: 10,
            bodies: vec![RigidBodySpec {
                id: "ball".into(),
                body_type: "dynamic".into(),
                shape: BodyShape::Circle { radius: 3.0 },
                position: Vec2 { x: 20.0, y: 0.0 },
                velocity: Vec2 { x: 5.0, y: 0.0 },
                force: None,
                impulse: None,
                mass: 1.0,
                restitution: 0.4,
                friction: 0.5,
                color: [255; 4],
            }],
            ..PhysicsScene::default()
        };
        let mut cache = SimulationCache::with_capacity(64);
        let _ = cache.evaluate(&s, 0.5, 30.0).unwrap();
        let resumed = cache.evaluate(&s, 1.0, 30.0).unwrap();
        let direct = s.evaluate(1.0).unwrap();
        let a = &resumed.bodies[0];
        let b = &direct.bodies[0];
        assert!((a.position.x - b.position.x).abs() < 1e-3);
        assert!((a.position.y - b.position.y).abs() < 1e-3);
        assert!((a.velocity.y - b.velocity.y).abs() < 1e-3);
    }
}
impl Default for PhysicsScene {
    fn default() -> Self {
        Self {
            fixed_dt: default_dt(),
            substeps: default_substeps(),
            gravity: Vec2::default(),
            wind: Vec2::default(),
            turbulence: 0.0,
            seed: 1,
            checkpoint_interval: default_checkpoint(),
            bodies: vec![],
            joints: vec![],
            springs: vec![],
            emitters: vec![],
            flocks: vec![],
            ropes: vec![],
            cloths: vec![],
            paths: vec![],
            noise_fields: vec![],
        }
    }
}
