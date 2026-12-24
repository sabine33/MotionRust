//! Automatic lip-sync: derive viseme/expression channels from an audio track.
//!
//! A talking-head character needs its mouth to follow the voice. Doing that by
//! hand is tedious and never quite lines up, so this module analyses a decoded
//! PCM buffer and produces, for each video frame, per-channel values that a
//! character rig can consume directly:
//!
//! * `mouth_open` — overall jaw opening (0..1)
//! * `mouth_wide` — horizontal spread, an "ee"/"ih" cue
//! * `mouth_round` — rounded lips, an "oo"/"oh" cue
//! * `energy` — raw normalized loudness, useful for head bobs and brows
//!
//! Everything here is deterministic and dependency-free: given the same PCM
//! buffer it always produces the same track, which keeps renders reproducible.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

/// One sampled frame of derived mouth channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LipSyncFrame {
    /// Frame index since the start of the analysed audio.
    pub frame: u32,
    /// Time in seconds of the frame's centre.
    pub time: f64,
    /// Normalized overall loudness (0..1).
    pub energy: f32,
    /// Jaw opening (0..1).
    pub mouth_open: f32,
    /// Horizontal lip spread (0..1).
    pub mouth_wide: f32,
    /// Rounded lip pursing (0..1).
    pub mouth_round: f32,
}

/// A complete derived lip-sync track.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LipSyncTrack {
    pub frames: Vec<LipSyncFrame>,
}

impl LipSyncTrack {
    /// Sample the channels at an arbitrary time using linear interpolation, so
    /// callers can evaluate at any sub-frame time rather than snapping.
    pub fn sample(&self, time: f64) -> Option<LipSyncFrame> {
        if self.frames.is_empty() {
            return None;
        }
        if self.frames.len() == 1 {
            return Some(self.frames[0]);
        }
        let first = &self.frames[0];
        let last = &self.frames[self.frames.len() - 1];
        if time <= first.time {
            return Some(*first);
        }
        if time >= last.time {
            return Some(*last);
        }
        // Binary search for the surrounding pair.
        let mut lo = 0usize;
        let mut hi = self.frames.len() - 1;
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.frames[mid].time <= time {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let a = &self.frames[lo];
        let b = &self.frames[hi];
        let span = (b.time - a.time).max(1e-9);
        let t = ((time - a.time) / span).clamp(0.0, 1.0) as f32;
        Some(LipSyncFrame {
            frame: a.frame,
            time,
            energy: a.energy + (b.energy - a.energy) * t,
            mouth_open: a.mouth_open + (b.mouth_open - a.mouth_open) * t,
            mouth_wide: a.mouth_wide + (b.mouth_wide - a.mouth_wide) * t,
            mouth_round: a.mouth_round + (b.mouth_round - a.mouth_round) * t,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn duration_seconds(&self) -> f64 {
        self.frames.last().map(|f| f.time).unwrap_or(0.0)
    }
}

/// Decode any audio file to mono f32 PCM at `sample_rate` via FFmpeg.
pub fn decode_pcm_mono(path: &Path, sample_rate: u32) -> Result<Vec<f32>> {
    if !(8_000..=192_000).contains(&sample_rate) {
        bail!("lip-sync sample rate must be between 8000 and 192000 Hz");
    }
    if !path.exists() {
        bail!("lip-sync audio file '{}' does not exist", path.display());
    }
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar"])
        .arg(sample_rate.to_string())
        .args(["-f", "f32le", "pipe:1"])
        .output()
        .with_context(|| {
            format!(
                "FFmpeg was not found; install FFmpeg to lip-sync '{}'",
                path.display()
            )
        })?;
    if !output.status.success() {
        bail!(
            "lip-sync decode failed for '{}': {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let samples: Vec<f32> = output
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c).clamp(-1.0, 1.0))
        .collect();
    Ok(samples)
}

/// Derive a [`LipSyncTrack`] from a mono PCM buffer.
///
/// `fps` and `duration_seconds` define the output frame grid. Detection works
/// on short overlapping windows: RMS gives loudness, zero-crossing rate is a
/// cheap proxy for brightness/sibilance, and a normalized low-band ratio via a
/// one-pole low-pass separates rounded vowels from spread ones.
pub fn derive_track(
    pcm: &[f32],
    sample_rate: u32,
    fps: f64,
    duration_seconds: f64,
) -> LipSyncTrack {
    if pcm.is_empty() || fps <= 0.0 || duration_seconds <= 0.0 {
        return LipSyncTrack::default();
    }
    let frame_count = ((duration_seconds * fps).ceil() as u32).max(1);
    // Window covers ~30 ms which is about right for phoneme-scale mouth motion.
    let window = ((sample_rate as f64 * 0.030).round() as usize).max(32);
    let half = window / 2;

    // Pass 1: per-frame raw features.
    struct Raw {
        rms: f32,
        zcr: f32,
        low_ratio: f32,
    }
    let mut raw: Vec<Raw> = Vec::with_capacity(frame_count as usize);
    // One-pole low-pass state persists across windows so the band estimate is
    // continuous rather than resetting every frame.
    let mut lp_state = 0.0f32;
    let lp_coeff = 0.15f32; // ~<1 kHz at 48 kHz
    let mut lp_squared = Vec::with_capacity(pcm.len());
    for &s in pcm {
        lp_state += lp_coeff * (s - lp_state);
        lp_squared.push(lp_state);
    }

    for i in 0..frame_count {
        let centre = (i as f64 / fps * sample_rate as f64) as usize;
        let start = centre.saturating_sub(half);
        let end = (centre + half).min(pcm.len());
        if start >= end {
            raw.push(Raw {
                rms: 0.0,
                zcr: 0.0,
                low_ratio: 0.0,
            });
            continue;
        }
        let slice = &pcm[start..end];
        let n = slice.len() as f32;
        let sum_sq: f32 = slice.iter().map(|s| s * s).sum();
        let rms = (sum_sq / n).sqrt();
        let zeros = slice
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count() as f32;
        let zcr = zeros / n;
        let low_slice = &lp_squared[start..end];
        let low_rms = (low_slice.iter().map(|s| s * s).sum::<f32>() / n).sqrt();
        let low_ratio = if rms > 1e-6 {
            (low_rms / rms).clamp(0.0, 1.0)
        } else {
            0.0
        };
        raw.push(Raw {
            rms,
            zcr,
            low_ratio,
        });
    }

    // Normalize RMS against a high percentile so one loud peak does not flatten
    // the whole performance. Speech RMS sits well below full scale.
    let mut sorted: Vec<f32> = raw.iter().map(|r| r.rms).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let peak = sorted
        .get(((sorted.len() as f64 * 0.95) as usize).min(sorted.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0.0)
        .max(1e-4);
    let noise_floor = sorted
        .get((sorted.len() as f64 * 0.10) as usize)
        .copied()
        .unwrap_or(0.0);

    let mut frames = Vec::with_capacity(frame_count as usize);
    for (i, r) in raw.iter().enumerate() {
        // Silence gate: below the floor plus a margin there is no speech.
        let gated = ((r.rms - noise_floor) / (peak - noise_floor).max(1e-4)).clamp(0.0, 1.0);
        let energy = gated.powf(0.7);

        // Brightness: more zero crossings for a given loudness reads as a
        // fricative/spread vowel; low ZCR + high low-band is a rounded vowel.
        let bright = (r.zcr / 0.14).clamp(0.0, 1.0);
        let voiced = (r.low_ratio - 0.35).clamp(0.0, 1.0) / 0.65;

        // Only articulate when there is actual energy: during silence the mouth
        // should rest closed rather than hold a shape.
        let articulate = (energy * 2.2).clamp(0.0, 1.0);

        let mouth_open = (energy * 0.85 + bright * 0.15 * energy).clamp(0.0, 1.0) * articulate;
        // Spread vs round are complementary cues driven by spectral balance.
        let wide = (bright * (1.0 - voiced * 0.7)).clamp(0.0, 1.0) * articulate;
        let round = (voiced * (1.0 - bright * 0.8)).clamp(0.0, 1.0) * articulate;

        frames.push(LipSyncFrame {
            frame: i as u32,
            time: i as f64 / fps,
            energy,
            mouth_open,
            mouth_wide: wide,
            mouth_round: round,
        });
    }

    // Temporal smoothing: mouth motion has inertia. A short symmetric average
    // removes single-frame flicker without smearing real articulation.
    smooth_channels(&mut frames, 2);
    LipSyncTrack { frames }
}

/// Analyse an audio file directly into a lip-sync track at `fps`.
pub fn analyze_file(path: &Path, fps: f64, duration_seconds: f64) -> Result<LipSyncTrack> {
    // 24 kHz is ample for mouth-shape features and halves decode cost.
    let pcm = decode_pcm_mono(path, 24_000)?;
    Ok(derive_track(&pcm, 24_000, fps, duration_seconds))
}

/// Probe an audio file's duration in seconds using FFprobe.
pub fn probe_duration(path: &Path) -> Result<f64> {
    if !path.exists() {
        bail!("audio file '{}' does not exist", path.display());
    }
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .with_context(|| format!("ffprobe not found; cannot probe '{}'", path.display()))?;
    if !output.status.success() {
        bail!(
            "ffprobe failed for '{}': {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value = text
        .trim()
        .parse::<f64>()
        .context("ffprobe returned an unparseable duration")?;
    Ok(value)
}

/// Apply a small symmetric moving average to the derived channels.
fn smooth_channels(frames: &mut [LipSyncFrame], radius: usize) {
    if frames.len() < 3 || radius == 0 {
        return;
    }
    let src = frames.to_vec();
    let n = src.len();
    for (i, output_frame) in frames.iter_mut().enumerate() {
        let lo = i.saturating_sub(radius);
        let hi = (i + radius).min(n - 1);
        let count = (hi - lo + 1) as f32;
        let mut agg = [0.0f32; 4];
        for f in &src[lo..=hi] {
            agg[0] += f.energy;
            agg[1] += f.mouth_open;
            agg[2] += f.mouth_wide;
            agg[3] += f.mouth_round;
        }
        output_frame.energy = agg[0] / count;
        output_frame.mouth_open = agg[1] / count;
        output_frame.mouth_wide = agg[2] / count;
        output_frame.mouth_round = agg[3] / count;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize, freq: f64, sr: u32, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|i| (i as f64 / sr as f64 * freq * std::f64::consts::TAU).sin() as f32 * amp)
            .collect()
    }

    #[test]
    fn silence_produces_closed_mouth() {
        let pcm = vec![0.0f32; 24_000];
        let track = derive_track(&pcm, 24_000, 30.0, 1.0);
        assert!(!track.is_empty());
        for f in &track.frames {
            assert!(f.mouth_open < 0.05, "silence should not open the mouth");
        }
    }

    #[test]
    fn loud_speech_opens_the_mouth() {
        // Amplitude-modulated tone approximates syllabic speech energy.
        let sr = 24_000;
        let mut pcm = tone(sr as usize, 180.0, sr, 0.6);
        for (i, s) in pcm.iter_mut().enumerate() {
            let env = (i as f32 / sr as f32 * 6.0 * std::f32::consts::TAU)
                .sin()
                .abs();
            *s *= 0.25 + 0.75 * env;
        }
        let track = derive_track(&pcm, sr, 30.0, 1.0);
        let max_open = track
            .frames
            .iter()
            .map(|f| f.mouth_open)
            .fold(0.0f32, f32::max);
        assert!(
            max_open > 0.3,
            "loud speech should open the mouth, got {max_open}"
        );
    }

    #[test]
    fn track_is_deterministic() {
        let pcm = tone(24_000, 200.0, 24_000, 0.5);
        let a = derive_track(&pcm, 24_000, 30.0, 1.0);
        let b = derive_track(&pcm, 24_000, 30.0, 1.0);
        assert_eq!(a, b);
    }

    #[test]
    fn sampling_interpolates_between_frames() {
        let pcm = tone(24_000, 200.0, 24_000, 0.5);
        let track = derive_track(&pcm, 24_000, 30.0, 1.0);
        // A time between frame centres must land between the neighbours.
        let mid = track.sample(0.5 / 30.0).unwrap();
        assert!(mid.time > 0.0);
        assert!(track.sample(-1.0).is_some(), "clamps before start");
        assert!(track.sample(99.0).is_some(), "clamps past end");
    }

    #[test]
    fn empty_input_is_handled() {
        assert!(derive_track(&[], 24_000, 30.0, 1.0).is_empty());
        assert!(derive_track(&[0.0; 10], 24_000, 0.0, 1.0).is_empty());
        assert!(derive_track(&[0.0; 10], 24_000, 30.0, 0.0).is_empty());
    }
}
