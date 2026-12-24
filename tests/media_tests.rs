use motionrust::assets::AssetCache;
use motionrust::lang::compile_project_file;
use motionrust::media::{
    analyze_audio, create_video_proxy, encode_audio, mux_audio_into_video, probe_video,
    render_audio_timeline, waveform_peaks, AudioRenderConfig, MediaCache,
};
use motionrust::render::render_evaluated_timeline_image_with_media;
use motionrust::timeline::TimelineEvaluator;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

struct TempProject(PathBuf);
impl TempProject {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("motionrust-media-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn fixture_project(dir: &Path) -> PathBuf {
    let video = dir.join("footage.mp4");
    let voice = dir.join("voice.wav");
    let music = dir.join("music.wav");
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=32x24:r=10:d=1",
            "-an",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&video)
        .status()
        .unwrap();
    assert!(status.success(), "could not create video fixture");
    for (path, frequency) in [(&voice, "660"), (&music, "220")] {
        let status = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
            ])
            .arg(format!(
                "sine=frequency={frequency}:sample_rate=48000:duration=1"
            ))
            .args(["-c:a", "pcm_s16le"])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success(), "could not create audio fixture");
    }
    let yaml = r##"
schema: motionrust/v2
validation: strict
project:
  name: "Media Integration Test"
  settings:
    width: 32
    height: 24
    fps: 10
    duration: 1s
assets:
  footage:
    type: video
    src: footage.mp4
    metadata: { fit: fill }
  narration:
    type: audio
    src: voice.wav
    metadata: { role: voiceover, volume: "0.9", fade_in: "0.05", compressor: "true", volume_keyframes: '[{"time":0,"value":0.5},{"time":0.8,"value":1.0}]' }
  music:
    type: audio
    src: music.wav
    metadata: { role: music, volume: "0.25", fade_out: "0.1", limiter: "true" }
compositions:
  - id: main
    layers: []
default_composition: main
default_timeline: master
timelines:
  - id: master
    duration: 1s
    tracks:
      - id: video_track
        order: 0
        clips:
          - { id: footage_clip, asset: footage, start: 0s, duration: 1s }
      - id: narration_track
        order: 1
        clips:
          - { id: narration_clip, asset: narration, start: 0.1s, duration: 0.8s }
      - id: music_track
        order: 2
        clips:
          - { id: music_clip, asset: music, start: 0s, duration: 1s }
"##;
    let path = dir.join("video.yaml");
    fs::write(&path, yaml).unwrap();
    path
}

#[test]
fn video_audio_timeline_renders_frames_mixes_and_muxes_end_to_end() {
    if !ffmpeg_available() {
        eprintln!("skipping FFmpeg integration test: ffmpeg is not installed");
        return;
    }
    let temp = TempProject::new();
    let project_path = fixture_project(&temp.0);
    let compiled = compile_project_file(&project_path, Default::default()).unwrap();
    let project = compiled
        .project
        .expect("strict MotionScript should compile");
    let timeline = project.timeline(Some("master")).unwrap();

    let footage = &project.assets["footage"].resolved_path;
    let probe = probe_video(footage).unwrap();
    assert_eq!((probe.width, probe.height), (32, 24));
    assert!((probe.average_frame_rate - 10.0).abs() < 0.01);

    let state = TimelineEvaluator::new(&project)
        .evaluate_at(Some("master"), 0.5)
        .unwrap();
    let mut asset_cache = AssetCache::new();
    let mut media_cache = MediaCache::with_capacity(8);
    let frame = render_evaluated_timeline_image_with_media(
        &project,
        &state,
        &mut asset_cache,
        &mut media_cache,
    )
    .unwrap();
    assert_eq!((frame.width(), frame.height()), (32, 24));
    let pixel = frame.get_pixel(16, 12);
    assert!(
        pixel[0] > 180 && pixel[1] < 80 && pixel[2] < 80,
        "expected decoded red video frame, got {pixel:?}"
    );
    let (hits, misses, count) = media_cache.stats();
    assert!(misses >= 1 && count >= 1);
    let _ = (hits, misses);

    let voice = &project.assets["narration"].resolved_path;
    let waveform = waveform_peaks(voice, 64).unwrap();
    assert_eq!(waveform.len(), 64);
    assert!(waveform.iter().any(|peak| *peak > 0.01));
    let analysis = analyze_audio(voice).unwrap();
    assert!(analysis.mean_volume_db.is_some());

    let proxy = temp.0.join("proxy.mp4");
    create_video_proxy(footage, &proxy, 16).unwrap();
    assert!(probe_video(&proxy).unwrap().width <= 16);

    let audio = temp.0.join("mix.wav");
    assert!(render_audio_timeline(&project, timeline, &audio).unwrap());
    assert!(
        audio.metadata().unwrap().len() > 100_000,
        "expected a 48 kHz stereo PCM mix"
    );
    let mp3 = temp.0.join("mix.mp3");
    encode_audio(&audio, &mp3, Some("96k")).unwrap();
    assert!(mp3.metadata().unwrap().len() > 1_000);
    let config = AudioRenderConfig {
        sample_rate: 48_000,
        channels: 6,
        channel_layout: "5.1".into(),
    };
    let surround = temp.0.join("surround.wav");
    assert!(motionrust::media::render_audio_timeline_with_config(
        &project, timeline, &surround, &config
    )
    .unwrap());
    let muxed = temp.0.join("final.mp4");
    mux_audio_into_video(footage, &audio, &muxed).unwrap();
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
        ])
        .arg(&muxed)
        .output()
        .unwrap();
    assert!(probe.status.success());
    assert!(
        !String::from_utf8_lossy(&probe.stdout).trim().is_empty(),
        "muxed file should contain an audio stream"
    );
}

#[test]
fn variable_frame_rate_video_is_probed_and_timestamp_decoded() {
    if !ffmpeg_available() {
        return;
    }
    let temp = TempProject::new();
    let video = temp.0.join("vfr.mp4");
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=32x24:rate=24:duration=1",
        ])
        .args([
            "-vf",
            "select='not(eq(mod(n,5),1))'",
            "-fps_mode",
            "vfr",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-an",
        ])
        .arg(&video)
        .status()
        .unwrap();
    assert!(status.success());
    let probe = probe_video(&video).unwrap();
    assert!(probe.variable_frame_rate, "expected VFR source: {probe:?}");
    let mut cache = MediaCache::with_capacity(4);
    let frame = cache.frame_at(&video, 0.12).unwrap();
    assert_eq!((frame.width(), frame.height()), (32, 24));
}

#[test]
fn video_probe_rejects_audio_only_media() {
    if !ffmpeg_available() {
        return;
    }
    let temp = TempProject::new();
    let audio = temp.0.join("audio.wav");
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=duration=0.1",
        ])
        .arg(&audio)
        .status()
        .unwrap();
    assert!(status.success());
    let error = probe_video(&audio).unwrap_err().to_string();
    assert!(error.contains("no video stream"), "{error}");
}

#[test]
fn media_runtime_cache_is_deterministic_for_repeated_timestamps() {
    if !ffmpeg_available() {
        return;
    }
    let temp = TempProject::new();
    let project_path = fixture_project(&temp.0);
    let compiled = compile_project_file(&project_path, Default::default()).unwrap();
    let project = compiled.project.unwrap();
    let asset = &project.assets["footage"];
    let mut cache = MediaCache::with_capacity(2);
    let a = cache.frame_at(&asset.resolved_path, 0.25).unwrap();
    let b = cache.frame_at(&asset.resolved_path, 0.25).unwrap();
    let c = cache.frame_at(&asset.resolved_path, 0.45).unwrap();
    let d = cache.frame_at(&asset.resolved_path, 0.15).unwrap();
    assert_eq!(*a, *b);
    assert_eq!(cache.stats().0, 1);
    assert_eq!(cache.memory_bytes(), 2 * 32 * 24 * 4);
    assert_eq!(*a, *c);
    assert_eq!(*a, *d);
    let pixel = a.get_pixel(0, 0);
    assert!(pixel[0] > 180 && pixel[1] < 80 && pixel[2] < 80);
}
