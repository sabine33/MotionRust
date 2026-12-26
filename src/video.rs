//! Pure-Rust video encoding: RGBA frames -> h264/AV1 `.mp4`, in-process.
//!
//! This is the single encoder for every render path (composition, timeline,
//! and JSON documents). No external binaries are ever spawned and no
//! intermediate image files are written: frames stream straight from the
//! renderer into the encoder and out to a single `.mp4`.
//!
//! The MP4 muxer is codec-agnostic — it muxes whatever coded packets the
//! active backend produces — so adding a new codec only means adding a new
//! [`Backend`] variant. AV1 uses rav1e + mp4_muxer; H.264 uses the pure-Rust
//! rusty_h264-encoder + muxide (Annex-B in, MP4 out). Both are pure Rust.
//!
//! Frames are pushed one at a time via [`VideoEncoder::push`]; the encoder
//! holds only one frame in flight, so memory stays flat regardless of
//! duration (the previous implementation buffered every frame first, which
//! cost ~2.5 GB for 10 s at 1080p).

use anyhow::{Context, Result};
use image::RgbaImage;
#[cfg(feature = "av1")]
use rav1e::prelude::*;
use std::fs::File;
#[cfg(feature = "h264")]
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::path::PathBuf;
use std::str::FromStr;

/// Container codec backing the muxer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    /// AV1 via rav1e (pure Rust, no external tools).
    Av1,
    /// H.264/AVC via the pure-Rust rusty_h264-encoder + muxide muxer.
    H264,
}

impl FromStr for VideoCodec {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "h264" | "avc" | "x264" | "" => Ok(VideoCodec::H264),
            "av1" | "rav1e" => {
                #[cfg(feature = "av1")]
                {
                    Ok(VideoCodec::Av1)
                }
                #[cfg(not(feature = "av1"))]
                {
                    anyhow::bail!(
                        "AV1 encoding requires the `av1` feature: rebuild with `cargo build --release --features av1`, or use `--codec h264`"
                    )
                }
            }
            other => {
                anyhow::bail!(
                    "unsupported codec '{other}'; the built-in encoder supports: h264, av1"
                )
            }
        }
    }
}

impl std::fmt::Display for VideoCodec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VideoCodec::Av1 => write!(f, "av1"),
            VideoCodec::H264 => write!(f, "h264"),
        }
    }
}

/// Encoder tuning. `quality` is the CLI-facing 0..=10 preset: higher is
/// smaller/slower output; `speed` is the encoder speed preset 0..=10
/// (higher is faster). They are deliberately separate: quality controls
/// quantizer, speed controls encoder effort.
#[derive(Debug, Clone, Copy)]
pub struct VideoSettings {
    pub quality: u8,
    pub speed: u8,
    /// Frames per second; must be set before the first frame is pushed.
    pub fps: f64,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            quality: 8,
            speed: 8,
            fps: 30.0,
        }
    }
}

impl VideoSettings {
    /// Map the 0..=10 quality preset onto a rav1e quantizer (255 = worst).
    #[cfg(feature = "av1")]
    fn quantizer(&self) -> usize {
        let q = self.quality.min(10) as i32;
        (200 - q * 14).clamp(1, 255) as usize
    }
}

/// Backend that turns RGBA frames into coded packets written to the shared
/// MP4 muxer. The muxer itself is codec-agnostic, so each backend only has to
/// produce bytes + key-frame flags.
#[allow(clippy::large_enum_variant)]
enum Backend {
    /// AV1 via rav1e.
    #[cfg(feature = "av1")]
    Av1(Av1Backend),
    /// H.264/AVC via rusty_h264-encoder.
    #[cfg(feature = "h264")]
    H264(H264Backend),
}

/// Rav1e-backed AV1 encoder state.
#[cfg(feature = "av1")]
struct Av1Backend {
    ctx: rav1e::Context<u8>,
    frames_written: u64,
}

/// H.264 encoder state (rusty_h264-encoder, pure Rust).
#[cfg(feature = "h264")]
struct H264Backend {
    encoder: rusty_h264_encoder::Encoder,
    frames_written: u64,
    fps: f64,
}

/// Detect whether an Annex-B access unit contains an IDR (keyframe) NAL unit.
/// IDR frames have NAL unit type 5.
#[cfg(feature = "h264")]
fn is_keyframe_annexb(data: &[u8]) -> bool {
    let mut i = 0;
    while i < data.len() {
        if data[i] == 0 && i + 2 < data.len() && data[i + 1] == 0 {
            let nal_pos = if data[i + 2] == 0 && i + 3 < data.len() && data[i + 3] == 1 {
                i + 4
            } else if data[i + 2] == 1 {
                i + 3
            } else {
                i += 1;
                continue;
            };
            if nal_pos < data.len() {
                let nal_type = data[nal_pos] & 0x1F;
                if nal_type == 5 {
                    return true;
                }
            }
            i = nal_pos + 1;
        } else {
            i += 1;
        }
    }
    false
}

/// Codec-specific MP4 muxer. AV1 uses the dependency-free `mp4_muxer`
/// (AV1/av01 only); H.264 uses `muxide` which accepts Annex-B NAL units
/// directly.
#[allow(clippy::large_enum_variant)]
enum MuxerBackend {
    #[cfg(feature = "av1")]
    Mp4(mp4_muxer::Mp4Writer<File>),
    #[cfg(feature = "h264")]
    Muxide(muxide::api::Muxer<File>),
}

/// Streaming codec-agnostic encoder. Construct with the frame size + codec,
/// [`push`](Self::push) each frame and [`finish`](Self::finish) to flush.
pub struct VideoEncoder {
    path: PathBuf,
    backend: Backend,
    muxer: MuxerBackend,
    width: u32,
    height: u32,
}

impl VideoEncoder {
    pub fn new(
        path: &Path,
        width: u32,
        height: u32,
        settings: VideoSettings,
        codec: VideoCodec,
    ) -> Result<Self> {
        // 4:2:0 chroma requires even dimensions.
        anyhow::ensure!(
            width > 0 && height > 0 && width.is_multiple_of(2) && height.is_multiple_of(2),
            "video dimensions must be positive and even, got {width}x{height}"
        );

        let fps = settings.fps.max(1.0);
        let file = File::create(path)
            .with_context(|| format!("creating output video {}", path.display()))?;

        let (backend, muxer) = match codec {
            VideoCodec::Av1 => {
                #[cfg(not(feature = "av1"))]
                {
                    anyhow::bail!(
                        "AV1 encoding requires the `av1` feature: rebuild with `cargo build --release --features av1`, or use `--codec h264`"
                    )
                }
                #[cfg(feature = "av1")]
                {
                    let mut enc = rav1e::EncoderConfig::with_speed_preset(settings.speed.min(10));
                    enc.width = width as usize;
                    enc.height = height as usize;
                    enc.time_base = rav1e::data::Rational::new(1, fps.round() as u64);
                    enc.chroma_sampling = rav1e::color::ChromaSampling::Cs420;
                    enc.bit_depth = 8;
                    enc.quantizer = settings.quantizer();
                    enc.low_latency = true;
                    enc.speed_settings = SpeedSettings::from_preset(settings.speed.min(10));

                    let cfg = rav1e::Config::new()
                        .with_encoder_config(enc)
                        .with_threads(0);
                    cfg.validate().map_err(rav1e_err)?;
                    let ctx = cfg.new_context().map_err(rav1e_err)?;
                    let muxer =
                        mp4_muxer::Mp4Writer::new(file, width, height, fps.round() as u32, 1)
                            .map_err(|e| anyhow::anyhow!("mp4 muxer init: {e:?}"))?;
                    (
                        Backend::Av1(Av1Backend {
                            ctx,
                            frames_written: 0,
                        }),
                        MuxerBackend::Mp4(muxer),
                    )
                }
            }
            VideoCodec::H264 => {
                #[cfg(not(feature = "h264"))]
                {
                    anyhow::bail!(
                        "H.264 encoding requires the `h264` feature: rebuild with `cargo build --release --features h264`"
                    )
                }
                #[cfg(feature = "h264")]
                {
                    // Map the 0..=10 quality preset onto a bitrate (higher = more bits).
                    let bitrate = (settings.quality as u32 * 400_000).max(500_000);
                    let mut cfg =
                        rusty_h264_encoder::EncoderConfig::new(width as usize, height as usize);
                    use rusty_h264_common::Profile;
                    cfg.profile = Profile::ConstrainedBaseline;
                    cfg.preset = rusty_h264_encoder::Preset::Balanced;
                    cfg.gop_size = 30;
                    cfg.bitrate = bitrate;
                    cfg.framerate = fps as f32;
                    // CAVLC + Baseline for widest phone-decoder compatibility.
                    cfg.cabac = false;
                    cfg.transform_8x8 = false;
                    let encoder = rusty_h264_encoder::Encoder::new(cfg)
                        .map_err(|e| anyhow::anyhow!("rusty_h264 encoder init: {e:?}"))?;
                    let muxer = muxide::api::MuxerBuilder::new(file)
                        .video(muxide::api::VideoCodec::H264, width, height, fps)
                        .build()
                        .map_err(|e| anyhow::anyhow!("muxide init: {e:?}"))?;
                    (
                        Backend::H264(H264Backend {
                            encoder,
                            frames_written: 0,
                            fps,
                        }),
                        MuxerBackend::Muxide(muxer),
                    )
                }
            }
        };

        Ok(Self {
            path: path.to_path_buf(),
            backend,
            muxer,
            width,
            height,
        })
    }

    /// Encode and write one RGBA frame. Dimensions must match the encoder.
    pub fn push(&mut self, frame: &RgbaImage) -> Result<()> {
        anyhow::ensure!(
            frame.width() == self.width && frame.height() == self.height,
            "frame size {}x{} does not match encoder size {}x{}",
            frame.width(),
            frame.height(),
            self.width,
            self.height
        );

        match &mut self.backend {
            #[cfg(feature = "av1")]
            Backend::Av1(b) => {
                let (y, u, v) =
                    rgba_to_yuv420(frame.as_raw(), self.width as usize, self.height as usize);
                let w = self.width as usize;
                let cw = w / 2;

                let mut rav_frame = b.ctx.new_frame();
                rav_frame.planes[0].copy_from_raw_u8(&y, w, 1);
                rav_frame.planes[1].copy_from_raw_u8(&u, cw, 1);
                rav_frame.planes[2].copy_from_raw_u8(&v, cw, 1);

                b.ctx.send_frame(rav_frame).map_err(rav1e_err)?;
                // Drain any packets rav1e has ready, writing each to the muxer.
                // `&mut self.muxer` borrows a disjoint field from `b` (self.backend).
                loop {
                    match b.ctx.receive_packet() {
                        Ok(pkt) => {
                            if let MuxerBackend::Mp4(m) = &mut self.muxer {
                                Self::write_packet(m, &pkt)?;
                            }
                        }
                        Err(EncoderStatus::NeedMoreData) | Err(EncoderStatus::EnoughData) => break,
                        Err(e) => return Err(rav1e_err(e)),
                    }
                }
                b.frames_written += 1;
            }
            #[cfg(feature = "h264")]
            Backend::H264(b) => {
                let (y, u, v) =
                    rgba_to_yuv420(frame.as_raw(), self.width as usize, self.height as usize);
                let yuv_frame = rusty_h264_common::YuvFrame {
                    width: self.width as usize,
                    height: self.height as usize,
                    y,
                    u,
                    v,
                };
                let access_unit = b.encoder.encode(&yuv_frame);
                if !access_unit.is_empty() {
                    let is_key = is_keyframe_annexb(&access_unit);
                    let pts = b.frames_written as f64 / b.fps;
                    match &mut self.muxer {
                        MuxerBackend::Muxide(m) => {
                            m.write_video(pts, &access_unit, is_key)
                                .map_err(|e| anyhow::anyhow!("muxide write_video: {e:?}"))?;
                        }
                        #[cfg(feature = "av1")]
                        _ => unreachable!(),
                    }
                }
                b.frames_written += 1;
            }
        }
        Ok(())
    }

    /// Flush buffered packets and finalize the container.
    pub fn finish(mut self) -> Result<u64> {
        let frames_written = match self.backend {
            #[cfg(feature = "av1")]
            Backend::Av1(mut b) => {
                b.ctx.flush();
                loop {
                    match b.ctx.receive_packet() {
                        Ok(pkt) => {
                            if let MuxerBackend::Mp4(m) = &mut self.muxer {
                                Self::write_packet(m, &pkt)?;
                            }
                        }
                        Err(EncoderStatus::Encoded) | Err(EncoderStatus::LimitReached) => break,
                        Err(EncoderStatus::NeedMoreData) | Err(EncoderStatus::EnoughData) => {
                            continue
                        }
                        Err(e) => return Err(rav1e_err(e)),
                    }
                }
                b.frames_written
            }
            #[cfg(feature = "h264")]
            Backend::H264(mut b) => {
                let remaining = b.encoder.flush();
                if !remaining.is_empty() {
                    let is_key = is_keyframe_annexb(&remaining);
                    let pts = b.frames_written as f64 / b.fps;
                    match &mut self.muxer {
                        MuxerBackend::Muxide(m) => {
                            m.write_video(pts, &remaining, is_key)
                                .map_err(|e| anyhow::anyhow!("muxide write_video: {e:?}"))?;
                        }
                        #[cfg(feature = "av1")]
                        _ => unreachable!(),
                    }
                }
                b.frames_written
            }
        };
        match self.muxer {
            #[cfg(feature = "av1")]
            MuxerBackend::Mp4(m) => {
                m.finish()
                    .map_err(|e| anyhow::anyhow!("mp4 finish: {e:?}"))?;
            }
            #[cfg(feature = "h264")]
            MuxerBackend::Muxide(m) => {
                m.finish()
                    .map_err(|e| anyhow::anyhow!("muxide finish: {e:?}"))?;
                Self::fix_tkhd_dimensions(&self.path, self.width, self.height)?;
            }
        }
        Ok(frames_written)
    }

    /// Normalize each tkhd track header to the spec (version 0) layout.
    ///
    /// muxide emits a hybrid header: version byte 0, but 64-bit duration and
    /// reserved fields, making a 96-byte box instead of the spec's 92-byte
    /// v0 box. Spec-compliant parsers read width/height at the v0 offsets
    /// (payload bytes 76/80) and instead land on muxide's matrix tail and
    /// width field, inventing bogus display dimensions — which players then
    /// turn into a bogus sample aspect ratio (the picture renders stretched
    /// a dozen-to-one and looks a few pixels tall). muxide's matrix `w`
    /// entry is also written as 0x4000_0000 instead of 1.0.
    ///
    /// We rewrite the payload in place with the standard v0 field layout
    /// (same box size, so no ancestor box sizes move; parsers read fields by
    /// offset and ignore the trailing padding), preserving the track ID and
    /// writing an identity matrix plus the true 16.16 fixed-point size.
    #[cfg(feature = "h264")]
    fn fix_tkhd_dimensions(path: &Path, width: u32, height: u32) -> Result<()> {
        fn children(buf: &[u8], start: usize, end: usize) -> Vec<(String, usize, usize)> {
            let mut out = Vec::new();
            let mut i = start;
            while i + 8 <= end && i + 8 <= buf.len() {
                let size32 = u32::from_be_bytes(buf[i..i + 4].try_into().unwrap()) as usize;
                let typ = String::from_utf8_lossy(&buf[i + 4..i + 8]).into_owned();
                let (size, hdr) = if size32 == 1 && i + 16 <= buf.len() {
                    (
                        u64::from_be_bytes(buf[i + 8..i + 16].try_into().unwrap()) as usize,
                        16,
                    )
                } else if size32 == 0 {
                    (end - i, 8)
                } else {
                    (size32, 8)
                };
                if size < hdr || i + size > buf.len() + 8 {
                    break;
                }
                out.push((typ, i, size.min(buf.len() - i)));
                i += size;
            }
            out
        }

        let mut f = File::options().read(true).write(true).open(path)?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;

        // Collect (payload_start, payload_len) for every trak/tkhd by proper
        // box parsing (a raw byte search could find 'tkhd' inside mdat).
        let mut targets: Vec<(usize, usize)> = Vec::new();
        for (typ, off, size) in children(&buf, 0, buf.len()) {
            if typ != "moov" {
                continue;
            }
            for (ttyp, toff, tsize) in children(&buf, off + 8, off + size) {
                if ttyp != "trak" {
                    continue;
                }
                for (ktyp, koff, ksize) in children(&buf, toff + 8, toff + tsize) {
                    if ktyp == "tkhd" && ksize > 8 {
                        targets.push((koff + 8, ksize - 8));
                    }
                }
            }
        }

        for (start, len) in targets {
            if len < 84 {
                continue;
            }
            // Preserve the track ID muxide assigned (payload bytes 12..16).
            let track_id: [u8; 4] = buf[start + 12..start + 16].try_into().unwrap();
            let mut payload = vec![0u8; len];
            payload[12..16].copy_from_slice(&track_id);
            // v0 layout: version/flags@0 creation@4 modification@8 trackID@12
            // reserved@16 duration@20 reserved@24..32 layer@32 alt_group@34
            // volume@36 (0 = video track) reserved@38, matrix@40..76,
            // width@76, height@80 — all other bytes stay zero.
            // Identity matrix diagonal entries a@40, d@56, w@72 (16.16 fixed).
            for off in [40usize, 56, 72] {
                payload[off..off + 4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            }
            payload[76..80].copy_from_slice(&width.wrapping_shl(16).to_be_bytes());
            payload[80..84].copy_from_slice(&height.wrapping_shl(16).to_be_bytes());
            buf[start..start + len].copy_from_slice(&payload);
        }

        f.seek(SeekFrom::Start(0))?;
        f.write_all(&buf)?;
        f.set_len(buf.len() as u64)?;
        Ok(())
    }

    /// Write one coded packet to the MP4 muxer.
    #[cfg(feature = "av1")]
    fn write_packet(muxer: &mut mp4_muxer::Mp4Writer<File>, pkt: &rav1e::Packet<u8>) -> Result<()> {
        let is_key = pkt.frame_type == FrameType::KEY;
        muxer
            .write_frame(&pkt.data, is_key)
            .map_err(|e| anyhow::anyhow!("mp4 write_frame: {e:?}"))
    }

    /// Convenience: encode a full slice of frames to `path` (buffers nothing
    /// beyond the frames already in the caller's slice).
    pub fn encode_frames(
        path: &Path,
        frames: &[RgbaImage],
        settings: VideoSettings,
        codec: VideoCodec,
    ) -> Result<u64> {
        let first = frames.first().context("no frames to encode")?;
        let mut encoder = VideoEncoder::new(path, first.width(), first.height(), settings, codec)?;
        for frame in frames {
            encoder.push(frame)?;
        }
        encoder.finish()
    }
}

#[cfg(feature = "av1")]
fn rav1e_err<E: std::fmt::Debug>(e: E) -> anyhow::Error {
    anyhow::anyhow!("rav1e encoder error: {e:?}")
}

/// Convert interleaved RGBA8 to planar YUV 4:2:0 (BT.601 limited range).
fn rgba_to_yuv420(rgba: &[u8], width: usize, height: usize) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let cw = width / 2;
    let ch = height / 2;
    let mut y_plane = vec![0u8; width * height];
    let mut u_plane = vec![0u8; cw * ch];
    let mut v_plane = vec![0u8; cw * ch];

    for py in 0..height {
        for px in 0..width {
            let i = (py * width + px) * 4;
            let a = rgba[i + 3] as f32 / 255.0;
            // Composite over black so transparent pixels encode as black,
            // not as their (undefined) colour channels.
            let r = rgba[i] as f32 * a;
            let g = rgba[i + 1] as f32 * a;
            let b = rgba[i + 2] as f32 * a;
            let yv = 16.0 + 0.256_788 * r + 0.504_129 * g + 0.097_906 * b;
            y_plane[py * width + px] = yv.round().clamp(0.0, 255.0) as u8;
        }
    }

    for cy in 0..ch {
        for cx in 0..cw {
            let mut r_sum = 0f32;
            let mut g_sum = 0f32;
            let mut b_sum = 0f32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let px = cx * 2 + dx;
                    let py = cy * 2 + dy;
                    let i = (py * width + px) * 4;
                    let a = rgba[i + 3] as f32 / 255.0;
                    r_sum += rgba[i] as f32 * a;
                    g_sum += rgba[i + 1] as f32 * a;
                    b_sum += rgba[i + 2] as f32 * a;
                }
            }
            let r = r_sum / 4.0;
            let g = g_sum / 4.0;
            let b = b_sum / 4.0;
            let u = 128.0 - 0.148_223 * r - 0.290_993 * g + 0.439_216 * b;
            let v = 128.0 + 0.439_216 * r - 0.367_788 * g - 0.071_426 * b;
            let idx = cy * cw + cx;
            u_plane[idx] = u.round().clamp(0.0, 255.0) as u8;
            v_plane[idx] = v.round().clamp(0.0, 255.0) as u8;
        }
    }

    (y_plane, u_plane, v_plane)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_codec() {
        assert_eq!("".parse::<VideoCodec>().unwrap(), VideoCodec::H264);
        assert_eq!("h264".parse::<VideoCodec>().unwrap(), VideoCodec::H264);
        assert_eq!("avc".parse::<VideoCodec>().unwrap(), VideoCodec::H264);
        assert_eq!("x264".parse::<VideoCodec>().unwrap(), VideoCodec::H264);
        #[cfg(feature = "av1")]
        {
            assert_eq!("av1".parse::<VideoCodec>().unwrap(), VideoCodec::Av1);
            assert_eq!("rav1e".parse::<VideoCodec>().unwrap(), VideoCodec::Av1);
        }
        #[cfg(not(feature = "av1"))]
        {
            assert!("av1".parse::<VideoCodec>().is_err());
            assert!("rav1e".parse::<VideoCodec>().is_err());
        }
        assert!("x265".parse::<VideoCodec>().is_err());
        assert!("vp9".parse::<VideoCodec>().is_err());
    }

    #[test]
    fn yuv_red() {
        let rgba: Vec<u8> = vec![
            255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
        ];
        let (y, _u, v) = rgba_to_yuv420(&rgba, 2, 2);
        assert_eq!(y.len(), 4);
        assert!((y[0] as i32 - 81).abs() <= 3, "red luma {}", y[0]);
        assert!(v[0] > 128, "red V {}", v[0]);
    }

    #[test]
    fn alpha_composites_over_black() {
        // Fully transparent white must encode as black, not white.
        let rgba: Vec<u8> = [255u8, 255, 255, 0].repeat(4);
        let (y, u, v) = rgba_to_yuv420(&rgba, 2, 2);
        assert!(y[0] <= 17, "transparent pixel luma {}", y[0]);
        assert!((u[0] as i32 - 128).abs() <= 1);
        assert!((v[0] as i32 - 128).abs() <= 1);
    }
}
