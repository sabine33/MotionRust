use std::collections::BTreeMap;

use crate::lang::units::RgbaColor;

/// A gradient color stop with normalized offset in `[0.0, 1.0]`.
#[derive(Debug, Clone, PartialEq)]
pub struct GradientStop {
    pub offset: f32,
    pub color: RgbaColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

/// Linear or radial gradient value.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub kind: GradientKind,
    pub angle_deg: f32,
    pub stops: Vec<GradientStop>,
}

impl Default for Gradient {
    fn default() -> Self {
        Self {
            kind: GradientKind::Linear,
            angle_deg: 0.0,
            stops: vec![
                GradientStop {
                    offset: 0.0,
                    color: RgbaColor::new(0, 0, 0, 255),
                },
                GradientStop {
                    offset: 1.0,
                    color: RgbaColor::new(255, 255, 255, 255),
                },
            ],
        }
    }
}

/// Vector path control points in 2D space.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PathPoints {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
}

/// 3D/2.5D camera properties.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraState {
    pub position: [f64; 3],
    pub target: [f64; 3],
    pub rotation_deg: [f64; 3],
    pub zoom: f64,
    pub fov_deg: f64,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 1000.0],
            target: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            zoom: 1.0,
            fov_deg: 45.0,
        }
    }
}

/// Canonical typed identifier for any animatable property.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PropertyId {
    PositionX,
    PositionY,
    PositionZ,
    Position,
    Width,
    Height,
    Size,
    Scale,
    ScaleX,
    ScaleY,
    ScaleZ,
    RotationX,
    RotationY,
    RotationZ,
    Rotation,
    Opacity,
    Fill,
    Color,
    Stroke,
    Background,
    Gradient,
    AnchorX,
    AnchorY,
    Anchor,
    PathPoints,
    StrokeWidth,
    CameraPositionX,
    CameraPositionY,
    CameraPositionZ,
    CameraPosition,
    CameraTargetX,
    CameraTargetY,
    CameraTargetZ,
    CameraTarget,
    CameraRotationX,
    CameraRotationY,
    CameraRotationZ,
    CameraRotation,
    CameraZoom,
    CameraFov,
    Custom(String),
}

impl PropertyId {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "x" | "position.x" => Self::PositionX,
            "y" | "position.y" => Self::PositionY,
            "z" | "position.z" => Self::PositionZ,
            "position" | "pos" => Self::Position,
            "width" | "w" | "size.width" | "size.w" => Self::Width,
            "height" | "h" | "size.height" | "size.h" => Self::Height,
            "size" => Self::Size,
            "scale" => Self::Scale,
            "scale.x" | "sx" => Self::ScaleX,
            "scale.y" | "sy" => Self::ScaleY,
            "scale.z" | "sz" => Self::ScaleZ,
            "rotation.x" | "rx" => Self::RotationX,
            "rotation.y" | "ry" => Self::RotationY,
            "rotation.z" | "rz" | "rotation" | "rotation_deg" => Self::RotationZ,
            "rotation_vec" => Self::Rotation,
            "opacity" | "alpha" => Self::Opacity,
            "fill" | "style.fill" => Self::Fill,
            "color" | "style.color" => Self::Color,
            "stroke" | "style.stroke" => Self::Stroke,
            "background" | "bg" => Self::Background,
            "gradient" | "style.gradient" => Self::Gradient,
            "anchor.x" => Self::AnchorX,
            "anchor.y" => Self::AnchorY,
            "anchor" => Self::Anchor,
            "path" | "path.points" | "points" => Self::PathPoints,
            "stroke_width" | "style.stroke_width" => Self::StrokeWidth,
            "camera.position.x" => Self::CameraPositionX,
            "camera.position.y" => Self::CameraPositionY,
            "camera.position.z" => Self::CameraPositionZ,
            "camera.position" => Self::CameraPosition,
            "camera.target.x" => Self::CameraTargetX,
            "camera.target.y" => Self::CameraTargetY,
            "camera.target.z" => Self::CameraTargetZ,
            "camera.target" => Self::CameraTarget,
            "camera.rotation.x" => Self::CameraRotationX,
            "camera.rotation.y" => Self::CameraRotationY,
            "camera.rotation.z" => Self::CameraRotationZ,
            "camera.rotation" => Self::CameraRotation,
            "camera.zoom" => Self::CameraZoom,
            "camera.fov" => Self::CameraFov,
            other => {
                let key = other.strip_prefix("custom.").unwrap_or(other);
                Self::Custom(key.to_string())
            }
        }
    }

    pub fn canonical_name(&self) -> String {
        match self {
            Self::PositionX => "position.x".into(),
            Self::PositionY => "position.y".into(),
            Self::PositionZ => "position.z".into(),
            Self::Position => "position".into(),
            Self::Width => "width".into(),
            Self::Height => "height".into(),
            Self::Size => "size".into(),
            Self::Scale => "scale".into(),
            Self::ScaleX => "scale.x".into(),
            Self::ScaleY => "scale.y".into(),
            Self::ScaleZ => "scale.z".into(),
            Self::RotationX => "rotation.x".into(),
            Self::RotationY => "rotation.y".into(),
            Self::RotationZ => "rotation.z".into(),
            Self::Rotation => "rotation".into(),
            Self::Opacity => "opacity".into(),
            Self::Fill => "fill".into(),
            Self::Color => "color".into(),
            Self::Stroke => "stroke".into(),
            Self::Background => "background".into(),
            Self::Gradient => "gradient".into(),
            Self::AnchorX => "anchor.x".into(),
            Self::AnchorY => "anchor.y".into(),
            Self::Anchor => "anchor".into(),
            Self::PathPoints => "path.points".into(),
            Self::StrokeWidth => "stroke_width".into(),
            Self::CameraPositionX => "camera.position.x".into(),
            Self::CameraPositionY => "camera.position.y".into(),
            Self::CameraPositionZ => "camera.position.z".into(),
            Self::CameraPosition => "camera.position".into(),
            Self::CameraTargetX => "camera.target.x".into(),
            Self::CameraTargetY => "camera.target.y".into(),
            Self::CameraTargetZ => "camera.target.z".into(),
            Self::CameraTarget => "camera.target".into(),
            Self::CameraRotationX => "camera.rotation.x".into(),
            Self::CameraRotationY => "camera.rotation.y".into(),
            Self::CameraRotationZ => "camera.rotation.z".into(),
            Self::CameraRotation => "camera.rotation".into(),
            Self::CameraZoom => "camera.zoom".into(),
            Self::CameraFov => "camera.fov".into(),
            Self::Custom(name) => format!("custom.{name}"),
        }
    }
}

/// Typed runtime value for any animatable property.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    Scalar(f64),
    Vec2([f64; 2]),
    Vec3([f64; 3]),
    Vec4([f64; 4]),
    Color(RgbaColor),
    Gradient(Gradient),
    Path(PathPoints),
}

impl PropertyValue {
    pub fn as_scalar(&self) -> Option<f64> {
        match self {
            PropertyValue::Scalar(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_vec2(&self) -> Option<[f64; 2]> {
        match self {
            PropertyValue::Vec2(v) => Some(*v),
            PropertyValue::Vec3(v) => Some([v[0], v[1]]),
            PropertyValue::Scalar(s) => Some([*s, *s]),
            _ => None,
        }
    }

    pub fn as_vec3(&self) -> Option<[f64; 3]> {
        match self {
            PropertyValue::Vec3(v) => Some(*v),
            PropertyValue::Vec2(v) => Some([v[0], v[1], 0.0]),
            PropertyValue::Scalar(s) => Some([*s, *s, *s]),
            _ => None,
        }
    }

    pub fn as_color(&self) -> Option<RgbaColor> {
        match self {
            PropertyValue::Color(c) => Some(*c),
            _ => None,
        }
    }
}

/// Complete evaluated property snapshot for an animated object at a given timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedProperties {
    pub position: [f64; 3],
    pub size: [f64; 2],
    pub scale: [f64; 3],
    pub rotation_deg: [f64; 3],
    pub opacity: f64,
    pub fill: Option<RgbaColor>,
    pub color: Option<RgbaColor>,
    pub stroke: Option<RgbaColor>,
    pub background: Option<RgbaColor>,
    pub gradient: Option<Gradient>,
    pub anchor: [f64; 2],
    pub path: Option<PathPoints>,
    pub stroke_width: Option<f64>,
    pub camera: CameraState,
    pub custom: BTreeMap<String, PropertyValue>,
}

impl Default for EvaluatedProperties {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            size: [0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            rotation_deg: [0.0, 0.0, 0.0],
            opacity: 1.0,
            fill: None,
            color: None,
            stroke: None,
            background: None,
            gradient: None,
            anchor: [0.0, 0.0],
            path: None,
            stroke_width: None,
            camera: CameraState::default(),
            custom: BTreeMap::new(),
        }
    }
}
