pub mod animation;
pub mod asset;
pub mod assets;
pub mod audit;
pub mod blocks;
pub mod compositing;
pub mod docs;
pub mod graphics;
pub mod lang;
pub mod preview;
pub mod render;
pub mod timeline;

pub mod character;
pub mod physics;
pub mod three_d;

pub mod media;

pub mod lipsync;

/// Streaming in-process video encoder (MP4; H.264 by default, AV1 with the
/// `av1` feature), shared by every render path. `--mp4` requires the `video`
/// feature (enabled by `h264`/`av1`).
#[cfg(feature = "video")]
pub mod video;
