# MotionRust Roadmap

MotionRust aims to be a complete, declarative, pure-Rust 2D motion-graphics
and video engine: any 2D explainer, promo, title sequence, data story,
character scene or social clip should be expressible in a single MotionScript
project and render deterministically without a GPU or browser.

This roadmap reflects the current public state (`v0.1.x`). Priorities may
change based on community feedback.

## Shipped in 0.1.0

- **Language & compiler** — MotionScript v2 (YAML/JSON), strict validation with
  located diagnostics, includes, components/instances, variables, v1 migration.
- **Animation & timeline** — tweens, keyframes, easings, expressions/scripting,
  tracks, clips, trims, speed, reverse, loops, freeze frames, time remapping,
  markers, events, nested compositions and cameras.
- **Graphics** — vector shapes, SVG documents, paths/morphs/trim, gradients,
  patterns, strokes, real typography and text-on-path, images, image sequences,
  sprites and sprite state machines, pure-CPU 2×2 SSAA rasterizer.
- **Compositing** — 14 blend modes and 17 effect types (blur, glow, shadows,
  rim light, color grading, grain, distortions, …).
- **Characters** — bone hierarchies, FK, two-bone IK, skinned meshes, sprite
  rigs, expressions/visemes and automatic audio-driven lip-sync.
- **Physics** — Rapier 2D rigid bodies/joints/springs plus deterministic
  particles, flocking, ropes, cloth, noise and path following.
- **Media** — FFmpeg-backed video/audio clips, ducking, mixing and AAC muxing;
  in-process pure-Rust AV1/H.264 MP4 encoding in the default build.
- **Tooling** — `check`, `frame`, `render` (incl. `--batch`), `snapshot`,
  `keyframes`, `lint`, `preview`, `docs`, `doctor`, `catalog`/`add`, `info`,
  `assets`, `migrate`; 9 built-in blocks; MotionRust capability benchmark.
- **Release engineering** — CI, automated versioning/changelog, cross-platform
  binary releases.

## Next (0.2.x candidates)

- [ ] **Interactivity/iteration speed** — faster incremental rendering and
      preview scrubbing; reusable render cache for static layers.
- [ ] **More examples and templates** — community showcase gallery, vertical
      social templates, data-story and slide-deck recipes.
- [ ] **Better diagnostics** — source spans/line-column pointers, richer lint
      suggestions, `motionrust explain <code>`.
- [ ] **Packaging** — crates.io publish, package-manager formulas, Docker image.
- [ ] **Docs & website** — dedicated landing page, rendered demo gallery,
      searchable schema reference.

## Later / exploratory

- [ ] **Lottie / dotLottie import** (capability gap #11).
- [ ] **Map / geodata overlays** on baked imagery (capability gap #12).
- [ ] **Performance** — SIMD rasterizer paths, multithreaded effect chains,
      optional GPU backend behind a feature flag.
- [ ] **Plugin / custom-node story** — safely extend object types and effects.

## Explicitly out of scope (for now)

- 3D engine / glTF / PBR rendering (capability gap #10)
- Browser-based editor
- Imperative scripting runtime inside projects (projects stay declarative;
  expressions cover procedural motion)
- Cloud rendering service

## Following along

- Watch [GitHub Releases](https://github.com/sabine33/MotionRust-Engine/releases)
  for every shipped version and changelog entry.
- Open a [feature request](https://github.com/sabine33/MotionRust-Engine/issues/new/choose)
  to propose a roadmap item.
