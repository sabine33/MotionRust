pub mod engine;
pub mod expression;
pub mod interpolate;
pub mod tracks;
pub mod types;

pub use engine::AnimationEngine;
pub use expression::{eval_expression_str, parse_expression, AudioChannels, ExpressionContext};
pub use interpolate::{
    cubic_bezier_solve, eval_damped_oscillation_progress, eval_easing_scalar, eval_keyframes,
    eval_spring_progress, DampedOscillationParams, Interpolate, InterpolationMode, Keyframe,
    KeyframeHandle, SpringParams, StepPosition,
};
pub use tracks::{
    AnimationCallback, AnimationEvent, AnimationEventKind, AnimationNode, AnimationPreset,
    AnimationTrack, CompositionMode, Constraint, PlaybackConfig, PropertyLink, RepeatCount,
    StaggerFrom, StaggerSpec,
};
pub use types::{
    CameraState, EvaluatedProperties, Gradient, GradientKind, GradientStop, PathPoints, PropertyId,
    PropertyValue,
};
