# MotionRust

**One file in. Cinema out. 2D and native 3D.** MotionRust is a declarative,
pure-Rust motion-graphics and video engine that turns a single **MotionScript**
YAML or JSON file into deterministic frames and video — 2D motion graphics and
z-buffered 3D scenes alike. Validate it, scrub it to any timestamp, and render
self-contained PNG frames or MP4 — no GPU, no browser, no imperative draw
code, no shader compilation.

[![CI](https://github.com/sabine33/MotionRust/actions/workflows/ci.yml/badge.svg)](https://github.com/sabine33/MotionRust/actions/workflows/ci.yml)
[![Release](https://github.com/sabine33/MotionRust/actions/workflows/release.yml/badge.svg)](https://github.com/sabine33/MotionRust/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/sabine33/MotionRust?sort=semver)](https://github.com/sabine33/MotionRust/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange.svg)](rust-toolchain.toml)
[![Changelog](https://img.shields.io/badge/changelog-Keep%20a%20Changelog-informational.svg)](CHANGELOG.md)

<table width="100%">
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-lumen"><img src="docs/assets/showcase-lumen.jpg" alt="Lumen — gradient silk ribbons, a glowing eclipse orb and serif typography" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-lumen"><strong>▶ Lumen</strong></a> — gradient light, blend modes &amp; serif type
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-orbital"><img src="docs/assets/showcase-orbital.jpg" alt="Orbital — a procedural space flyby with a ringed gas giant, moon and comet" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-orbital"><strong>▶ Orbital</strong></a> — a procedural space flyby
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-afterglow"><img src="docs/assets/showcase-afterglow.jpg" alt="Afterglow — a synthwave sunset drive with a striped sun, palms, perspective grid and glowing sports car" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-afterglow"><strong>▶ Afterglow</strong></a> — outrun sun, scrolling grid &amp; vector car
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-wander"><img src="docs/assets/showcase-wander.jpg" alt="Wander — a paper-cut travel postcard with mountains, hot-air balloon and a paper plane leaving a dotted trail" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-wander"><strong>▶ Wander</strong></a> — a paper-cut parallax postcard
    </td>
  </tr>
  <tr>
    <td colspan="2" width="100%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-solar-system"><img src="docs/assets/showcase-solar-system.jpg" alt="The Solar System — a native 3D orrery with the Sun, eight banded planets, moons, Saturn's rings and orbit guides" width="62%"></a><br>
      <a href="https://motionrust.pages.dev/#film-solar-system"><strong>▶ The Solar System</strong></a> — native CPU 3D: procedural planets, point-light Sun, Saturn's rings, starfield, bloom
    </td>
  </tr>
</table>

<p align="center"><strong><a href="https://motionrust.pages.dev/#examples">▶ Watch all five films at motionrust.pages.dev</a></strong><br><sub>Four 8-second 2D shorts plus a 10-second native 3D solar system — every frame rendered from one YAML file, no GPU, no browser, no footage.</sub></p>

```bash
motionrust render my-video/video.yaml --output my-video/out --mp4
```

```
 my-video/video.yaml ─► parse (YAML|JSON) ─► includes merge ─► validate
                     ─► typed IR (CompiledProject) ─► evaluate time t
                     ─► 2D raster (2×2 SSAA) + native 3D pass (z-buffer, PBR-lite, bloom)
                     ─► RGBA ─► PNG frames / H.264 MP4 (AV1 optional)
```

Same file → identical pixels on every machine and every run.

Website: **[motionrust.pages.dev](https://motionrust.pages.dev)** · [Website source](https://github.com/sabine33/MotionRust-Landing-Page) · [Agent skill](https://github.com/sabine33/motionrust-skill)

---

## Download

### Install in one line (Linux & macOS)

```bash
curl -fsSL https://motionrust.pages.dev/install.sh | sh
```

The script detects your OS/architecture, downloads the latest release, verifies
its SHA-256 checksum, and installs `motionrust` to `~/.local/bin` (or
`/usr/local/bin` if writable). Fallback if the site isn't reachable:

```bash
curl -fsSL https://raw.githubusercontent.com/sabine33/MotionRust-Landing-Page/main/site/install.sh | sh
```

### Prebuilt archives

Prebuilt binaries are published automatically for **Linux, macOS and Windows**
on the [latest GitHub Release](https://github.com/sabine33/MotionRust/releases/latest):

| Platform | Download |
| :-- | :-- |
| **Linux x86_64** | [`motionrust-linux-x86_64.tar.gz`](https://github.com/sabine33/MotionRust/releases/latest/download/motionrust-linux-x86_64.tar.gz) |
| **Linux arm64** | [`motionrust-linux-aarch64.tar.gz`](https://github.com/sabine33/MotionRust/releases/latest/download/motionrust-linux-aarch64.tar.gz) |
| **macOS Intel (.dmg)** | [`motionrust-macos-x86_64.dmg`](https://github.com/sabine33/MotionRust/releases/latest/download/motionrust-macos-x86_64.dmg) |
| **macOS Apple Silicon (.dmg)** | [`motionrust-macos-aarch64.dmg`](https://github.com/sabine33/MotionRust/releases/latest/download/motionrust-macos-aarch64.dmg) |
| **Windows x86_64** | [`motionrust-windows-x86_64.zip`](https://github.com/sabine33/MotionRust/releases/latest/download/motionrust-windows-x86_64.zip) |
| **Checksums** | [`SHA256SUMS.txt`](https://github.com/sabine33/MotionRust/releases/latest/download/SHA256SUMS.txt) |

Each archive contains the `motionrust` binary, `README.md`, `LICENSE` and
`CHANGELOG.md`. The macOS `.dmg` additionally includes an `install.sh` helper:
open the disk image and run `bash install.sh` (or copy `motionrust` somewhere on
your `PATH`). Verify downloads with:

```bash
sha256sum -c SHA256SUMS.txt
```

### Install with Cargo

```bash
# Directly from GitHub
cargo install --git https://github.com/sabine33/MotionRust --locked

# Or from a local checkout
git clone https://github.com/sabine33/MotionRust.git
cd MotionRust
cargo install --path . --locked
```

Or build from source without installing:

```bash
cargo build --release            # full build (includes in-process MP4 encoder)
./target/release/motionrust --version
```

---

## Quick start

Copy this to `demo.yaml` (from the repository root, so the bundled font path
resolves):

```yaml
schema: motionrust/v1
validation: strict
project:
  name: "Demo"
  settings: {width: 960, height: 540, fps: 30, duration: 4s, background: "#0b1020"}

compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: box
            type: rounded-rect
            position: [120, 200]
            size: [180, 140]
            corner_radius: 18
            style: {fill: "#16233f", stroke: "#38bdf8", stroke_width: 2}
            animations:
              - {property: x, from: 120, to: 640, start: 0s, duration: 3s, easing: ease-out}
              - {property: rotation, from: 0, to: 180, start: 0s, duration: 3s, easing: linear}

          - id: title
            type: text
            text: "HELLO MOTIONRUST"
            position: [120, 400]
            text_reveal: {mode: characters, start: 0.4s, duration: 1.4s}
            style:
              font: "assets/DejaVuSans-Bold.ttf"
              font_size: 56
              color: "#f8fafc"
              letter_spacing: 4
    effects:
      - {type: vignette, amount: 0.3, radius: 0.5, softness: 0.4}
      - {type: grain, amount: 0.015, seed: 7}
```

```bash
motionrust check  demo.yaml
motionrust frame  demo.yaml --time 2s --output preview.png
motionrust render demo.yaml --output out --mp4
```

---

## Why MotionRust?

- **Text you can diff and review.** A video project is a declarative YAML/JSON
  file, not a binary editor project. Version it, template it, generate it.
- **Deterministic by construction.** No wall-clock time, no unseeded
  randomness. The same project renders identical frames everywhere.
- **Runs anywhere.** CPU software rasterizer with 2×2 supersampling — no GPU
  or browser required. Silent MP4 encoding (H.264 by default, AV1 opt-in) is
  built in, no FFmpeg needed for the video path.
- **Friendly to humans and AI agents.** Typed IR, strict validation with
  located `E0xx`/`W0xx` diagnostics, `lint`, `snapshot`, `keyframes`, live
  `preview`, built-in `docs`, and a comprehensive
  [MotionScript agent skill](https://github.com/sabine33/motionrust-skill)
  (`npx skills add sabine33/motionrust-skill`).
- **Declarative and extensible.** Variables + batch rendering, includes,
  reusable components/blocks, scripting expressions, character rigs,
  lip-sync, 2D physics, 2D/2.5D cameras and a native CPU 3D renderer
  (`camera.projection: perspective`, `type: mesh`, `type: light`).

---

## Examples

**Showcase films** — five original shorts, each a single MotionScript file: four 8-second 2D films in [`examples/showcase/`](examples/showcase/) and a 10-second native 3D solar system in [`examples/3d-solar-system/`](examples/3d-solar-system/). Click a poster above to watch them on [motionrust.pages.dev](https://motionrust.pages.dev/#examples), then read or remix the YAML:

| Film | What it shows | Source |
| :-- | :-- | :-- |
| **Lumen** — editorial light study | Gradient silk ribbons, screen blends, glossy eclipse orb, orbital rings, serif reveal, camera push, grain + chromatic aberration | [`examples/showcase/lumen/`](examples/showcase/lumen/) |
| **Orbital** — procedural flyby | Twinkling starfield, banded ringed gas giant, moon, comet, HUD callouts, trig-driven orbits | [`examples/showcase/orbital/`](examples/showcase/orbital/) |
| **Afterglow** — synthwave drive | Striped outrun sun, layered mountains, palms, scrolling perspective grid, vector sports car with glowing lamps | [`examples/showcase/afterglow/`](examples/showcase/afterglow/) |
| **Wander** — paper-cut postcard | Four-layer parallax valley, snow caps, river, pines, hiker, balloon, Bézier paper plane with dotted trail | [`examples/showcase/wander/`](examples/showcase/wander/) |
| **The Solar System** — native 3D orrery | Perspective camera, z-buffered spheres, procedural Sun/Earth/gas giants, Saturn's tilted rings, orbit guides, Earth's Moon + Galilean moons, starfield/nebula, bloom + filmic tone mapping | [`examples/3d-solar-system/`](examples/3d-solar-system/) |

The five **bundled feature examples** cover individual subsystems and are all runnable from a fresh clone:

- [`examples/graphics-typography/`](examples/graphics-typography/) — shapes, gradients, patterns, SVG, trim/morph paths, rich text, text-on-path.
- [`examples/character-physics/`](examples/character-physics/) — rigs, IK, sprite atlas, Rapier rigid bodies, particles, flocking, rope and cloth.
- [`examples/talking-head/`](examples/talking-head/) — skinned face with automatic lip-sync from `voiceover.wav`.
- [`examples/full-schema/`](examples/full-schema/) — one strict-valid project touching the entire MotionScript language.
- [`examples/3d-solar-system/`](examples/3d-solar-system/) — native CPU 3D: procedural Sun, eight planets, moons, Saturn's rings, orbit guides, starfield and close-up scenes.

```bash
# Render a showcase film with its original score (FFmpeg muxes the audio)
motionrust check  examples/showcase/lumen/video.yaml
motionrust render examples/showcase/lumen/video.yaml --timeline film --output out/lumen --mp4

# Bundled feature examples
motionrust render examples/graphics-typography/video.yaml --composition showcase --output out/graphics --mp4
motionrust render examples/character-physics/video.yaml --output out/character-physics --mp4
motionrust render examples/talking-head/talking_head.yaml --timeline main --output out/talking-head --mp4
motionrust render examples/3d-solar-system/video.yaml --composition solar_system --output out/solar-system --mp4
motionrust check  examples/full-schema/video.yaml
```

See [`examples/README.md`](examples/README.md) and [`examples/showcase/README.md`](examples/showcase/README.md) for details on every project.

---

## Capabilities & roadmap

### ✅ Shipped today

- [x] **MotionScript language** — schema `motionrust/v1` (YAML/JSON), baseline
  units, palettes, defaults, inheritance, variables, includes,
  components/instances, strict/permissive validation with located
  `E0xx`/`W0xx` diagnostics.
- [x] **Vector graphics** — rect, rounded-rect, circle, ellipse, line, polygon,
  star, SVG paths and documents; solid, linear/radial gradient, checker and
  stripe paints; multi-pass strokes, dashes, trim-path, clip paths, morph paths.
- [x] **Typography** — real font metrics, wrapping, tracking, rich spans, timed
  reveals, text-on-path, font registry and fallbacks.
- [x] **Images & sprites** — PNG/JPEG/WebP/GIF (animated), image sequences
  (`%0Nd`), sprite sheets and sprite state machines.
- [x] **Animation engine** — tweens, keyframes, cubic-bezier/steps/spring
  easings, repeats, yoyo, presets, and scripting expressions (`let`, blocks,
  `if/else`, functions, deterministic `hash`/`noise`/`fbm`, math builtins).
- [x] **Timeline engine** — tracks, clips, trims, speed, reverse, loop modes,
  freeze frames, time remapping, markers, events, nested compositions.
- [x] **Compositing** — 14 blend modes and 17 effect types (blur, glow,
  shadows, rim light, color grade, grain, chromatic aberration, distortions…).
- [x] **2D / 2.5D camera** — zoom, pan, roll and animatable tracks.
- [x] **Native 3D rendering (Phase 1)** — opt-in `camera.projection: perspective`
  with FOV and near/far clipping; z-buffered CPU triangle rasterizer; procedural
  mesh primitives (`sphere`, `box`, `plane`, `torus`, `ring`, `cylinder`,
  `cone`, `disc`) and inline vertex/face meshes; 3D transforms and animation
  (`position`/`rotation`/`scale` triples); procedural material patterns
  (`earth`, `bands` with storm spots, `mars`, `rock`, `sun`, `rings`, `noise`);
  point/directional/ambient lights; two-sided transparent ring pass;
  atmospheric limb glow; procedural starfield/nebula sky; bloom, ACES tone
  mapping and SSAA (`motionrust docs 3d`).
- [x] **Characters** — bones, FK, two-bone IK, weighted meshes + textures,
  expression/viseme channels, sprite rigs, state machines and audio lip-sync.
- [x] **Physics** — Rapier 2D rigid bodies, joints, springs, particles,
  flocking, ropes, cloth, noise fields and Catmull-Rom paths.
- [x] **Media & encoding** — FFmpeg/ffprobe media clips, ducking, WAV mix, AAC
  muxing, plus an in-process pure-Rust H.264 MP4 encoder (AV1 opt-in).
- [x] **Authoring & QA tooling** — `lint`, `snapshot`, `keyframes`, live
  `preview`, `docs`, `doctor`, `--var` overrides, batch rendering, and a
  `catalog` / `add` library of 9 reusable blocks.
- [x] **Ship anywhere** — deterministic CPU software rasterizer with 2×2 SSAA;
  no GPU, browser, or FFmpeg required for the core video path.

### 🚧 In progress & planned — the climb to Level 20

- [ ] **Level 11 · 3D rendering core** — Phase 1 shipped: perspective camera,
  depth buffer, 3D meshes, transforms and transparent back-to-front sorting;
  depth of field and further 3D core work remain.
- [ ] **Level 12 · Materials & lighting** — Phase 1 ships procedural material
  patterns, point/directional/ambient lights and atmospheric rim glow; PBR
  textures, spot lights, shadows, environment maps and normal maps remain.
- [ ] **Level 13 · 3D pipeline & interop** — glTF/GLB import, extruded text,
  billboard layers, and 2D↔3D compositing in a single composition.
- [ ] **Level 14 · 3D physics** — rigid bodies, joints, cloth and collisions in
  three dimensions on the same deterministic physics core.
- [ ] **Level 15 · Motion ecosystem** — Lottie/dotLottie import, map and
  geodata overlays, and a declarative chart / data-viz language.
- [ ] **Level 16 · Speed engineering** — SIMD rasterizer, multithreaded effect
  chains, static-layer render cache, optional GPU backend behind a feature flag.
- [ ] **Level 17 · Extensibility** — safe plugin runtime for custom object
  types, effects and importers.
- [ ] **Level 18 · Developer experience** — source spans in diagnostics,
  `motionrust explain <code>`, searchable docs, crates.io, Docker and package
  managers.
- [ ] **Level 19 · Interactive studio** — instant scrubbing, live reload,
  visual inspector, asset browser, and a browser-based editor.
- [ ] **Level 20 · The one-file studio** — unified 2D + 3D cinematic engine
  with characters, physics, audio, real-time preview and deterministic offline
  rendering, all from portable MotionScript. No GPU lock-in, no browser tax,
  human- and agent-native.

**Definition of done for every level:** schema + strict validation + docs
(`docs/` and `motionrust docs`) + a runnable example + automated tests/snapshot
checks + release notes. 🧪

## CLI

```
motionrust check      PROJECT [--strict|--permissive]
motionrust info       PROJECT
motionrust assets     PROJECT
motionrust frame      PROJECT [--composition ID | --timeline ID] [--time 1.5s] [--output out.png]
motionrust render     PROJECT [--composition ID | --timeline ID] [--output DIR] [--mp4]
                      [--quality 0..10] [--speed 0..10] [--batch rows.json] [--var k=v ...]
motionrust snapshot   PROJECT [--range 0s,4s --samples 4] [--at 1.2s] [--output DIR]
motionrust keyframes  PROJECT
motionrust lint       PROJECT
motionrust preview    PROJECT
motionrust docs       [TOPIC]
motionrust doctor     [PROJECT] [--json]
motionrust catalog    [QUERY] [--tag TAG] [--json]
motionrust add        BLOCK --output FILE
```

- `check` → validate/compile only, prints `OK: name (N compositions, M timelines, K assets)`.
- `frame` → one PNG/JPEG at `--time` (`seconds`, `500ms`, `1.5m`, `90f`).
- `render` → `frame_000000.png…` into a directory; `--mp4` streams frames into
  `final.mp4`. A timeline with audio also writes `final_with_audio.mp4`.
- `--mp4` is included in the default build and requires even canvas dimensions.
- Run `motionrust docs` to list built-in guides, or `motionrust docs variables`,
  `docs expressions`, `docs camera`, `docs 3d`, etc.

## Documents

| File | What it is |
| :-- | :-- |
| [`docs/motionscript-guide.md`](docs/motionscript-guide.md) | **Start here.** Task-oriented guide: build, iterate, verify frames without eyes, gotchas list. |
| [`docs/schema.md`](docs/schema.md) | Complete field reference, effect catalogue, diagnostics, characters, physics, 3D, media, JSON/includes. |
| [`docs/3d.md`](docs/3d.md) | Native 3D renderer guide: mesh primitives, materials, lights, perspective camera, sky/bloom and limits (`motionrust docs 3d`). |
| [`examples/full-schema/video.yaml`](examples/full-schema/video.yaml) | One strict-valid project covering the entire MotionScript schema. |
| [`skills/motionrust-video/SKILL.md`](skills/motionrust-video/SKILL.md) | Agent skill: workflow, cheatsheet, cookbook, troubleshooting for authoring MotionRust videos. Also published at [motionrust-skill](https://github.com/sabine33/motionrust-skill) (`npx skills add sabine33/motionrust-skill`). |
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Public roadmap and project status. |
| [`CHANGELOG.md`](CHANGELOG.md) | Release history (auto-generated on every release). |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Development setup, checks, commit and release conventions. |
| [MotionRust-Landing-Page](https://github.com/sabine33/MotionRust-Landing-Page) | Website source (deployed at [motionrust.pages.dev](https://motionrust.pages.dev)) and one-line `install.sh`. |

## Object model in one table

| `type` | Draws | Key fields |
| :-- | :-- | :-- |
| `rect` / `rectangle` / `shape` | rectangle (rounded if radius) | `size`, `corner_radius`, `radius` |
| `rounded-rect` | rounded rectangle | `corner_radius` |
| `circle` | circle inscribed in `size` | `radius` |
| `ellipse` | ellipse in `size` | |
| `line` | stroke, horizontal by default | `vertices`, `stroke` |
| `polygon` | regular polygon or explicit vertices | `sides`, `vertices` |
| `star` | star | `star_points`, `inner_radius` |
| `path` | SVG path data | `path`, `vertices`, `closed`, `morph_path`, `morph` |
| `svg` | flat shapes from an SVG document, or inline path data | `path`, `asset`/`src` |
| `text` | glyph outlines from a real font | `text`/`spans`, `style.font*`, `text_reveal`, `text_path` |
| `image` | raster image | `asset`/`src`, `size` |
| `sprite` | cell from a sprite sheet | `asset`, `frame_w`, `frame_h`, `columns`, `animation` or `sprite_states` |
| `group` | nothing; a transform container | `children`, `animations` |
| `null` / `empty` | nothing; a transform container | |
| `instance` | expansion of a `component` | `component`, `props` |

Every object shares: `id`, `parent`, `visible`, `position`, `size`, `anchor`,
`pivot`, `rotation`, `scale`, `opacity`, `blend_mode`, `clip_path`,
`modifiers`, `style`, `effects`, `animations`, `children`.

Coordinates are **top-left origin, +y down**. `position` places the object's
`anchor` (default `top-left`; `center` is common). Rotation pivots on `pivot`
(default = anchor). Children are local to the parent and inherit its animated
transform.

## Build

Requirements:

- Rust **1.90+** (edition 2021)
- **NASM** on Linux x86_64 only when building `--features av1` (AV1 assembly)
- **FFmpeg + ffprobe on `PATH`** only for decoding video/audio media clips,
  audio analysis/lip-sync, and muxing audio into `final_with_audio.mp4`
- A TTF/OTF font for text. A redistributable DejaVu Sans Bold font ships at
  `assets/DejaVuSans-Bold.ttf`.

```bash
# Default build — includes the pure-Rust H.264 MP4 encoder (`--mp4`)
cargo build --release

# PNG-only build (fastest; `--mp4` unavailable)
cargo build --release --no-default-features

# Add AV1 encoding (`--codec av1`, pulls in rav1e; slower to compile)
cargo build --release --features av1
```

Development checks:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

## Architecture

```
src/
  main.rs                CLI: check / info / assets / frame / render / snapshot / lint / preview / docs / doctor / catalog / add
  lib.rs                 public modules
  lang/
    ast.rs               serde AST mirroring the document
    units.rs             Length / Angle / TimeValue / Opacity / Anchor / Color
    mod.rs               schema baseline constant (`motionrust/v1`)
    diagnostics.rs       located diagnostics, strict/permissive policy
    compiler.rs          AST → CompiledProject, includes merge, validation
    ir.rs                typed IR (CompiledProject/Composition/Layer/Object/…)
  animation/             typed evaluators: interpolate, tracks, expression, engine
  timeline/              timebase, model, evaluator (clips → scene at t)
  graphics/              path, paint, raster (2×2 SSAA), text layout, SVG reader
  compositing.rs         blend modes, effect chains, masks, target pool
  character.rs           rigs, FK/IK, skinned meshes, state machines
  physics.rs             Rapier 2D + deterministic particles/flock/rope/cloth
  three_d/               native CPU 3D: mesh primitives, procedural textures,
                         perspective camera, z-buffer rasterizer, lights, sky,
                         bloom + tone mapping
  media.rs               FFmpeg/ffprobe video+audio pipelines, mixing, mux
  lipsync.rs             audio analysis → mouth channels
  video.rs               in-process H.264 (default) + optional AV1 + MP4 mux
  render.rs              evaluated state → pixels
  audit.rs               lint / QA checks
  blocks.rs              built-in block library
  docs.rs                embedded documentation topics
  preview.rs             live preview server
```

The renderer consumes **only evaluated state**. Compilation, evaluation and
rasterization are separate stages, which is why timelines, nested
compositions and stills all share one rendering path.

## Design guarantees

- **Deterministic.** No wall-clock, no unseeded randomness, seeded nodes for
  grain/displacement/physics/flocking.
- **Fail loudly.** Strict validation rejects unknown keys instead of ignoring
  them; unsupported SVG elements are reported, never silently dropped.
- **No hidden network.** Remote asset loading is off by default and not used
  by the CLI.
- **No GPU required.** CPU software raster, 2×2 supersampling, and a native
  z-buffered 3D pass behind `camera.projection: perspective`.

## Limitations worth knowing

- CPU raster: 1080p long-form video takes minutes to hours. Design small,
  render final.
- Silent MP4 encoding is in-process (H.264 via `rusty_h264` by default; AV1 via
  `rav1e` with `--features av1`);
  FFmpeg/ffprobe are required for media asset decoding, lip-sync audio
  analysis and audio muxing.
- Character rigging and physics are powerful but schema-heavy; start from the
  examples.
- `includes:` fails to parse when the *main project* is JSON (YAML projects
  with any include format work).
- Include `src` paths resolve from the **main project's** directory, not the
  include's folder; write them from the project root.
- Unrecognised **easing names** degrade silently to `linear`; unrecognised
  **properties** are errors.
- Native 3D rendering (Phase 1 / Level 11 core) is available via
  `camera.projection: perspective` and `type: mesh` / `type: light` objects
  (`motionrust docs 3d`). It covers perspective camera, z-buffered meshes,
  procedural materials, lights, rings, sky, bloom and tone mapping; shadows,
  glTF import, extruded text and 3D physics are later milestones on the
  roadmap above.

## Release signing

Unsigned downloads trigger Gatekeeper/SmartScreen warnings. The release
workflow supports automatic code signing and notarization when signing secrets
are configured — see [`docs/SIGNING.md`](docs/SIGNING.md) for all OSes:
macOS Developer ID + notarization, Windows Authenticode, and Linux GPG.
Without those secrets, releases are unsigned and OS warnings may appear.

## Releasing

Releases are fully automated on every push to `main` that passes CI:

1. [Conventional Commits](https://www.conventionalcommits.org/) are inspected
   since the last tag to choose the next SemVer version.
2. `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md` are updated, committed with
   `[skip ci]` and tagged `vX.Y.Z`.
3. Release binaries are built for Linux, macOS and Windows, checksummed, and
   published to GitHub Releases.

See [`docs/RELEASING.md`](docs/RELEASING.md) for details and manual triggers.

## Contributing

Contributions are welcome! Read [`CONTRIBUTING.md`](CONTRIBUTING.md) and
[`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) first. For security issues, follow
[`SECURITY.md`](SECURITY.md) — please report privately.

## License

[MIT](LICENSE) © Sabin Khanal. The bundled DejaVu Sans font is under its own
permissive license — see [`assets/DEJAVU-FONT-LICENSE.txt`](assets/DEJAVU-FONT-LICENSE.txt).
