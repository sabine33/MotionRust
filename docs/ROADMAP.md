# MotionRust Roadmap

**One file in. Cinema out. 2D and native 3D.** MotionRust is building the
one-file motion studio: a complete, declarative, pure-Rust motion-graphics and
video engine where any 2D or 3D explainer, promo, title sequence, data story,
character scene or social clip is expressible in a single MotionScript project
and renders deterministically without a GPU or browser.

This roadmap reflects the current public state (`v0.1.x`). Priorities may
change based on community feedback.

## Shipped (Levels 1–10)

- [x] **Language & compiler** — MotionScript schema `motionrust/v1` (YAML/JSON)
  baseline, strict validation with located diagnostics, includes,
  components/instances and variables.
- [x] **Animation & timeline** — tweens, keyframes, easings, expressions and
  scripting, tracks, clips, trims, speed, reverse, loops, freeze frames, time
  remapping, markers, events, nested compositions and cameras.
- [x] **Graphics** — vector shapes, SVG documents, paths/morphs/trim,
  gradients, patterns, strokes, real typography and text-on-path, images, image
  sequences, sprites and sprite state machines, pure-CPU 2×2 SSAA rasterizer.
- [x] **Compositing** — 14 blend modes and 17 effect types (blur, glow,
  shadows, rim light, color grading, grain, distortions, …).
- [x] **2D / 2.5D camera** — zoom, pan, roll and animatable tracks.
- [x] **Native 3D rendering (Phase 1)** — perspective camera, z-buffered mesh
  rasterizer, procedural primitives and inline meshes, 3D transforms and
  animation, procedural material patterns, point/directional/ambient lights,
  transparent rings, starfield/nebula sky, bloom and filmic tone mapping.
- [x] **Characters** — bone hierarchies, FK, two-bone IK, skinned meshes, sprite
  rigs, expressions/visemes and automatic audio-driven lip-sync.
- [x] **Physics** — Rapier 2D rigid bodies/joints/springs plus deterministic
  particles, flocking, ropes, cloth, noise and path following.
- [x] **Media** — FFmpeg-backed video/audio clips, ducking, mixing and AAC
  muxing; in-process pure-Rust AV1/H.264 MP4 encoding in the default build.
- [x] **Tooling** — `check`, `frame`, `render` (incl. `--batch`), `snapshot`,
  `keyframes`, `lint`, `preview`, `docs`, `doctor`, `catalog`/`add`, `info`,
  `assets`; 9 built-in blocks; variables + batch rendering.
- [x] **Release engineering** — CI, automated versioning/changelog, cross-platform
  binary releases.

## The climb to Level 20

Every level ships with schema + strict validation + docs + a runnable example +
automated tests/snapshot checks + release notes.

- [ ] **Level 11 · 3D rendering core** — Phase 1 shipped: perspective camera,
  depth buffer, 3D meshes, transforms and transparent back-to-front sorting;
  depth of field and further 3D core work remain.
- [ ] **Level 12 · Materials & lighting** — Phase 1 ships procedural material
  patterns, point/directional/ambient lights and atmospheric rim glow; PBR
  textures, spot lights, shadows, environment maps and normal maps remain.
- [ ] **Level 13 · 3D pipeline & interop** — glTF/GLB import, extruded text,
  billboard layers, and 2D↔3D compositing in one composition.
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

### Additional in-progress plans

- [ ] **Cloud rendering service** — optional hosted batch rendering for teams
  and CI, alongside local deterministic rendering.
- [ ] **Optional imperative runtime** — an escape hatch for procedural scenes
  while keeping declarative MotionScript as the default authoring model.

## Following along

- Watch [GitHub Releases](https://github.com/sabine33/MotionRust/releases)
  for every shipped version and changelog entry.
- Open a [feature request](https://github.com/sabine33/MotionRust/issues/new/choose)
  to propose a roadmap item.
