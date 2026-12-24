//! Live preview server: `motionrust preview PROJECT` serves a small HTML
//! viewer with a scrubber/play controls and renders frames on demand through
//! the same deterministic CPU renderer used by `render`.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use image::{codecs::jpeg::JpegEncoder, DynamicImage, RgbaImage};
use serde::Serialize;

use crate::assets::AssetCache;
use crate::lang::ir::CompiledProject;
use crate::media::MediaCache;
use crate::render::{render_composition_image, render_evaluated_timeline_image_with_media};
use crate::timeline::TimelineEvaluator;

#[derive(Debug, Clone)]
pub struct PreviewOptions {
    pub composition: Option<String>,
    pub timeline: Option<String>,
    pub host: String,
    pub port: u16,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self {
            composition: None,
            timeline: None,
            host: "127.0.0.1".to_string(),
            port: 4173,
        }
    }
}

#[derive(Debug, Serialize)]
struct CompMeta {
    id: String,
    name: String,
    width: u32,
    height: u32,
    fps: f64,
    duration: f64,
    objects: usize,
}

#[derive(Debug, Serialize)]
struct TimelineMeta {
    id: String,
    name: String,
    fps: f64,
    duration: f64,
}

#[derive(Debug, Serialize)]
struct PreviewMeta {
    name: String,
    width: u32,
    height: u32,
    fps: f64,
    duration: f64,
    default_composition: String,
    default_timeline: Option<String>,
    compositions: Vec<CompMeta>,
    timelines: Vec<TimelineMeta>,
    variables: std::collections::BTreeMap<String, String>,
}

struct FrameRequest {
    time: f64,
    composition: Option<String>,
    timeline: Option<String>,
    format: String,
    scale: f64,
    reply: mpsc::Sender<Result<Vec<u8>, String>>,
}

/// Handle to a running preview server (used by tests to stop it cleanly).
pub struct PreviewServer {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl PreviewServer {
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the non-blocking accept loop immediately.
        let _ = TcpStream::connect(self.addr);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for PreviewServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn selection_meta(
    project: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
) -> (u32, u32, f64, f64) {
    let tl_id = timeline.or_else(|| {
        if composition.is_none() {
            project.default_timeline.as_deref()
        } else {
            None
        }
    });
    if let Some(id) = tl_id {
        if let Some(tl) = project.timeline(Some(id)) {
            return (
                project.settings.width,
                project.settings.height,
                tl.fps().max(1.0),
                tl.duration_seconds.max(0.0),
            );
        }
    }
    match project.composition(composition) {
        Some(c) => (
            c.width,
            c.height,
            c.fps.max(1.0),
            c.duration_seconds.max(0.0),
        ),
        None => (
            project.settings.width,
            project.settings.height,
            project.settings.fps.max(1.0),
            project.settings.duration_seconds.max(0.0),
        ),
    }
}

fn build_meta(
    project: &CompiledProject,
    composition: Option<&str>,
    timeline: Option<&str>,
) -> PreviewMeta {
    let (width, height, fps, duration) = selection_meta(project, composition, timeline);
    PreviewMeta {
        name: project.name.clone(),
        width,
        height,
        fps,
        duration,
        default_composition: project.default_composition.clone(),
        default_timeline: project.default_timeline.clone(),
        compositions: project
            .compositions
            .iter()
            .map(|c| CompMeta {
                id: c.id.clone(),
                name: c.name.clone(),
                width: c.width,
                height: c.height,
                fps: c.fps.max(1.0),
                duration: c.duration_seconds.max(0.0),
                objects: c.layers.iter().map(|l| l.objects.len()).sum(),
            })
            .collect(),
        timelines: project
            .timelines
            .iter()
            .map(|t| TimelineMeta {
                id: t.id.clone(),
                name: t.name.clone(),
                fps: t.fps().max(1.0),
                duration: t.duration_seconds.max(0.0),
            })
            .collect(),
        variables: project.variables.clone(),
    }
}

fn encode_image(img: &RgbaImage, format: &str, scale: f64) -> Result<Vec<u8>, String> {
    let mut image = img.clone();
    if scale > 0.0 && (scale - 1.0).abs() > 0.01 {
        let nw = ((image.width() as f64 * scale).round() as u32).max(1);
        let nh = ((image.height() as f64 * scale).round() as u32).max(1);
        image = image::imageops::resize(&image, nw, nh, image::imageops::FilterType::Triangle);
    }
    let mut bytes = Vec::new();
    if format.eq_ignore_ascii_case("png") {
        DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .map_err(|e| format!("encoding PNG: {e}"))?;
    } else {
        let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 86);
        encoder
            .encode_image(&DynamicImage::ImageRgba8(image))
            .map_err(|e| format!("encoding JPEG: {e}"))?;
    }
    Ok(bytes)
}

/// Render a single preview frame using the project's selection defaults.
#[allow(clippy::too_many_arguments)]
pub fn render_preview_frame(
    project: &CompiledProject,
    asset_cache: &mut AssetCache,
    media_cache: &mut MediaCache,
    time: f64,
    composition: Option<&str>,
    timeline: Option<&str>,
    format: &str,
    scale: f64,
) -> Result<Vec<u8>> {
    let tl_id = timeline.or_else(|| {
        if composition.is_none() {
            project.default_timeline.as_deref()
        } else {
            None
        }
    });
    let img = if let Some(id) = tl_id {
        let tl = project
            .timeline(Some(id))
            .with_context(|| format!("timeline '{id}' not found"))?;
        let duration = tl.duration_seconds.max(0.0);
        let t = clamp_time(time, duration, tl.fps().max(1.0));
        let evaluator = TimelineEvaluator::new(project);
        let state = evaluator.evaluate_at(Some(id), t)?;
        render_evaluated_timeline_image_with_media(project, &state, asset_cache, media_cache)?
    } else {
        let comp = project.composition(composition).with_context(|| {
            format!(
                "composition '{}' not found",
                composition.unwrap_or(&project.default_composition)
            )
        })?;
        let t = clamp_time(time, comp.duration_seconds.max(0.0), comp.fps.max(1.0));
        render_composition_image(comp, t, asset_cache)?
    };
    encode_image(&img, format, scale).map_err(|e| anyhow!(e))
}

fn clamp_time(time: f64, duration: f64, fps: f64) -> f64 {
    if !time.is_finite() {
        return 0.0;
    }
    let max_t = (duration - 1.0 / fps.max(1.0)).max(0.0);
    time.clamp(0.0, max_t)
}

fn worker_loop(project: CompiledProject, rx: mpsc::Receiver<FrameRequest>) {
    let mut asset_cache = AssetCache::new();
    let mut media_cache = MediaCache::default();
    while let Ok(req) = rx.recv() {
        let result = render_preview_frame(
            &project,
            &mut asset_cache,
            &mut media_cache,
            req.time,
            req.composition.as_deref(),
            req.timeline.as_deref(),
            &req.format,
            req.scale,
        )
        .map_err(|e| e.to_string());
        let _ = req.reply.send(result);
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_client(
    mut stream: TcpStream,
    html: Arc<String>,
    meta_json: Arc<String>,
    tx: mpsc::Sender<FrameRequest>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 64 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let request = String::from_utf8_lossy(&buf);
    let first = request.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" {
        write_response(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"GET only",
        );
        return;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    match path {
        "/" | "/index.html" => {
            write_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        "/meta" => {
            write_response(
                &mut stream,
                "200 OK",
                "application/json",
                meta_json.as_bytes(),
            );
        }
        "/frame" => {
            let time = query_param(query, "t")
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let composition = query_param(query, "composition").filter(|s| !s.is_empty());
            let timeline = query_param(query, "timeline").filter(|s| !s.is_empty());
            let format = query_param(query, "format").unwrap_or_else(|| "jpg".to_string());
            let scale = query_param(query, "scale")
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(1.0)
                .clamp(0.1, 2.0);
            let (reply_tx, reply_rx) = mpsc::channel();
            let req = FrameRequest {
                time,
                composition,
                timeline,
                format: format.clone(),
                scale,
                reply: reply_tx,
            };
            if tx.send(req).is_err() {
                write_response(
                    &mut stream,
                    "503 Service Unavailable",
                    "text/plain",
                    b"renderer stopped",
                );
                return;
            }
            match reply_rx.recv() {
                Ok(Ok(bytes)) => {
                    let ctype = if format.eq_ignore_ascii_case("png") {
                        "image/png"
                    } else {
                        "image/jpeg"
                    };
                    write_response(&mut stream, "200 OK", ctype, &bytes);
                }
                Ok(Err(err)) => {
                    write_response(
                        &mut stream,
                        "500 Internal Server Error",
                        "text/plain",
                        err.as_bytes(),
                    );
                }
                Err(_) => {
                    write_response(
                        &mut stream,
                        "503 Service Unavailable",
                        "text/plain",
                        b"renderer stopped",
                    );
                }
            }
        }
        _ => {
            write_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
    }
}

/// Start the preview server on a background thread and return its handle.
pub fn start_preview(project: CompiledProject, options: PreviewOptions) -> Result<PreviewServer> {
    let meta = build_meta(
        &project,
        options.composition.as_deref(),
        options.timeline.as_deref(),
    );
    let meta_json = Arc::new(serde_json::to_string(&meta)?);
    let html = Arc::new(viewer_html().to_string());
    let (tx, rx) = mpsc::channel::<FrameRequest>();
    thread::Builder::new()
        .name("motionrust-preview-render".into())
        .spawn(move || worker_loop(project, rx))
        .context("spawning preview render worker")?;
    let addr = format!("{}:{}", options.host, options.port);
    let listener =
        TcpListener::bind(&addr).with_context(|| format!("binding preview server on {addr}"))?;
    listener.set_nonblocking(true)?;
    let local_addr = listener.local_addr()?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let join = thread::Builder::new()
        .name("motionrust-preview-http".into())
        .spawn(move || loop {
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let html = html.clone();
                    let meta_json = meta_json.clone();
                    let tx = tx.clone();
                    thread::spawn(move || handle_client(stream, html, meta_json, tx));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(15));
                }
                Err(_) => break,
            }
        })
        .context("spawning preview HTTP thread")?;
    Ok(PreviewServer {
        addr: local_addr,
        stop,
        join: Some(join),
    })
}

/// Run the preview server in the foreground until the process is stopped.
pub fn run_preview(project: CompiledProject, options: PreviewOptions) -> Result<()> {
    let server = start_preview(project, options)?;
    println!(
        "Preview running at http://{}/ (Ctrl-C to stop)",
        server.addr
    );
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

/// Start a preview from a project file path (convenience for callers/tests).
pub fn start_preview_from_path(
    project_path: &Path,
    compile_options: crate::lang::CompileOptions,
    options: PreviewOptions,
) -> Result<PreviewServer> {
    let output = crate::lang::compile_project_file(project_path, compile_options)?;
    let compiled = output.project.ok_or_else(|| {
        anyhow!(
            "compilation failed with {} error(s)",
            output.report.error_count()
        )
    })?;
    start_preview(compiled, options)
}

fn viewer_html() -> &'static str {
    r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>MotionRust Preview</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body { margin: 0; background: #0b0e14; color: #e2e8f0; font: 14px/1.4 ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif; }
  header { display: flex; flex-wrap: wrap; gap: 12px; align-items: center; padding: 12px 16px; border-bottom: 1px solid #1e293b; }
  header h1 { font-size: 15px; margin: 0; font-weight: 600; letter-spacing: .02em; }
  header .spacer { flex: 1; }
  select, button { background: #111827; color: #e2e8f0; border: 1px solid #334155; border-radius: 8px; padding: 6px 10px; font: inherit; }
  button { cursor: pointer; }
  button.primary { background: #2563eb; border-color: #3b82f6; font-weight: 600; }
  main { display: flex; flex-direction: column; align-items: center; padding: 16px; gap: 12px; }
  .stage { max-width: 100%; max-height: calc(100vh - 190px); border-radius: 10px; overflow: hidden; background: #000; box-shadow: 0 10px 40px rgba(0,0,0,.5); }
  .stage img { display: block; max-width: 100%; max-height: calc(100vh - 190px); width: auto; height: auto; }
  .controls { width: min(1100px, 100%); display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .controls input[type=range] { flex: 1; accent-color: #3b82f6; }
  .time { font-variant-numeric: tabular-nums; min-width: 170px; text-align: right; color: #94a3b8; }
  .meta { color: #64748b; font-size: 12px; }
  .error { color: #f87171; }
</style>
</head>
<body>
<header>
  <h1 id="title">MotionRust Preview</h1>
  <span class="meta" id="meta"></span>
  <span class="spacer"></span>
  <label class="meta">View <select id="view"></select></label>
</header>
<main>
  <div class="stage"><img id="frame" alt="frame"></div>
  <div class="controls">
    <button id="play" class="primary">▶ Play</button>
    <input id="scrub" type="range" min="0" max="1" step="0.033333" value="0">
    <span class="time" id="time">0.00s / 0.00s</span>
  </div>
  <div class="meta" id="status">loading…</div>
</main>
<script>
(function () {
  const img = document.getElementById('frame');
  const scrub = document.getElementById('scrub');
  const playBtn = document.getElementById('play');
  const timeEl = document.getElementById('time');
  const metaEl = document.getElementById('meta');
  const titleEl = document.getElementById('title');
  const statusEl = document.getElementById('status');
  const viewSel = document.getElementById('view');
  let meta = null;
  let view = { composition: null, timeline: null };
  let t = 0, playing = false, raf = null, playStart = 0, playFrom = 0;
  let inFlight = false, pending = false;
  let lastUrl = null;

  function currentDuration() {
    if (view.timeline && meta.timelines) {
      const tl = meta.timelines.find(x => x.id === view.timeline);
      if (tl) return { fps: tl.fps, duration: tl.duration };
    }
    if (view.composition && meta.compositions) {
      const c = meta.compositions.find(x => x.id === view.composition);
      if (c) return { fps: c.fps, duration: c.duration };
    }
    return { fps: meta.fps, duration: meta.duration };
  }

  function query() {
    const p = new URLSearchParams();
    p.set('t', t.toFixed(4));
    if (view.timeline) p.set('timeline', view.timeline);
    else if (view.composition) p.set('composition', view.composition);
    p.set('scale', window.devicePixelRatio > 1 ? '1' : '1');
    return p.toString();
  }

  function render() {
    if (inFlight) { pending = true; return; }
    inFlight = true;
    fetch('/frame?' + query())
      .then(r => { if (!r.ok) return r.text().then(txt => { throw new Error(txt); }); return r.blob(); })
      .then(blob => {
        const url = URL.createObjectURL(blob);
        img.onload = () => { if (lastUrl) URL.revokeObjectURL(lastUrl); lastUrl = url; };
        img.src = url;
        updateTime();
        statusEl.textContent = 'ready';
        statusEl.className = 'meta';
      })
      .catch(err => { statusEl.textContent = 'render error: ' + err.message; statusEl.className = 'meta error'; })
      .finally(() => { inFlight = false; if (pending) { pending = false; render(); } });
  }

  function updateTime() {
    const { duration, fps } = currentDuration();
    scrub.max = Math.max(0, duration - 1 / fps).toFixed(4);
    scrub.step = (1 / fps).toFixed(4);
    scrub.value = t;
    timeEl.textContent = t.toFixed(2) + 's / ' + duration.toFixed(2) + 's';
  }

  function setTime(nt, force) {
    const { duration, fps } = currentDuration();
    const maxT = Math.max(0, duration - 1 / fps);
    t = Math.min(maxT, Math.max(0, nt));
    if (force) { scrub.value = t; timeEl.textContent = t.toFixed(2) + 's / ' + duration.toFixed(2) + 's'; }
    render();
  }

  function tick(now) {
    if (!playing) return;
    const { duration, fps } = currentDuration();
    const elapsed = (now - playStart) / 1000;
    let nt = playFrom + elapsed;
    if (nt >= duration) { nt = 0; playStart = now; playFrom = 0; }
    t = Math.min(Math.max(0, duration - 1 / fps), nt);
    scrub.value = t;
    timeEl.textContent = t.toFixed(2) + 's / ' + duration.toFixed(2) + 's';
    render();
    raf = requestAnimationFrame(tick);
  }

  function togglePlay() {
    playing = !playing;
    if (playing) {
      playBtn.textContent = '❚❚ Pause';
      playFrom = t;
      playStart = performance.now();
      raf = requestAnimationFrame(tick);
    } else {
      playBtn.textContent = '▶ Play';
      if (raf) cancelAnimationFrame(raf);
    }
  }

  scrub.addEventListener('input', () => {
    if (playing) togglePlay();
    setTime(parseFloat(scrub.value), false);
  });
  playBtn.addEventListener('click', togglePlay);
  window.addEventListener('keydown', (e) => {
    if (e.code === 'Space') { e.preventDefault(); togglePlay(); }
    if (e.code === 'ArrowRight') { if (playing) togglePlay(); setTime(t + 1 / currentDuration().fps, false); }
    if (e.code === 'ArrowLeft') { if (playing) togglePlay(); setTime(t - 1 / currentDuration().fps, false); }
  });
  viewSel.addEventListener('change', () => {
    const val = viewSel.value;
    view = { composition: null, timeline: null };
    if (val.startsWith('tl:')) view.timeline = val.slice(3);
    else view.composition = val.slice(5);
    if (playing) togglePlay();
    t = 0;
    updateTime();
    render();
  });

  fetch('/meta').then(r => r.json()).then(m => {
    meta = m;
    titleEl.textContent = m.name + ' — MotionRust Preview';
    metaEl.textContent = m.width + '×' + m.height + ' · ' + m.fps + ' fps · ' + m.duration.toFixed(2) + 's';
    const opts = [];
    if (m.timelines && m.timelines.length) {
      for (const tl of m.timelines) opts.push({ v: 'tl:' + tl.id, label: 'timeline: ' + tl.name });
    }
    if (m.compositions && m.compositions.length) {
      for (const c of m.compositions) opts.push({ v: 'comp:' + c.id, label: 'composition: ' + c.name });
    }
    for (const o of opts) {
      const el = document.createElement('option');
      el.value = o.v; el.textContent = o.label;
      viewSel.appendChild(el);
    }
    if (m.default_timeline) { view.timeline = m.default_timeline; viewSel.value = 'tl:' + m.default_timeline; }
    else { view.composition = m.default_composition; viewSel.value = 'comp:' + m.default_composition; }
    if (opts.length <= 1) viewSel.style.display = 'none';
    updateTime();
    render();
  }).catch(err => { statusEl.textContent = 'failed to load metadata: ' + err; });
})();
</script>
</body>
</html>
"#
}
