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

/// Streaming in-process video encoder (AV1/MP4), shared by every render path.
/// Enabled by the `video` feature; `--mp4` requires it.
#[cfg(feature = "video")]
pub mod video;
