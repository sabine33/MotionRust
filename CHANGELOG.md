# Changelog

All notable changes to MotionRust are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Entries are generated automatically from [Conventional Commits](https://www.conventionalcommits.org/)
by `scripts/release.py` during the release workflow.

## [Unreleased]

### Added

- **Native 3D renderer (Phase 1 / Level 11 core)** in `src/three_d/`: pure-CPU
  perspective camera, near-plane clipping, z-buffered triangle rasterizer,
  procedural sky (starfield + nebula), PBR-lite shading with point /
  directional / ambient lights, atmospheric limb glow, transparent ring pass,
  bloom, ACES tone mapping and SSAA.
- **MotionScript 3D schema**: `type: mesh` (`sphere`, `box`, `plane`, `torus`,
  `ring`, `cylinder`, `cone`, `disc`, or inline `vertices`/`faces`) with
  procedural `material` patterns (`solid`, `noise`, `bands`, `earth`, `mars`,
  `rock`, `sun`, `rings`, oval storm spots, emission, atmosphere),
  `type: light`, 3D object transforms (`position`/`scale`/`rotation` triples,
  animatable `position.z`, `rotation.x/y/z`, `scale.z`) and camera fields
  (`projection: perspective`, `fov`, `near`/`far`, `sky`, `bloom`, `exposure`,
  `ssaa`). New strict diagnostics `E112`/`E113`.
- `examples/3d-solar-system/` — a procedural 3D solar system with four
  compositions (`solar_system`, `earth_moon`, `jupiter`, `saturn`) covering
  planets, moons, Saturn's rings, orbit guides, starfield and overlays.
- New dependencies: `glam` (3D math) and `noise` (deterministic procedural
  textures); both MIT/Apache-2.0.

## [0.2.0] - 2026-12-26

### Added

- default to H.264 and make AV1 opt-in for faster builds

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.6...v0.2.0

## [0.1.6] - 2026-12-26

### Documentation

- **skill:** plan-first token-lean workflow, ask format, web research

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.5...v0.1.6

## [0.1.5] - 2026-12-25

### Documentation

- showcase the four films with clickable poster grids

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.4...v0.1.5

## [0.1.4] - 2026-12-24

### Fixed

- **release:** build Linux arm64 binaries on Ubuntu 22.04 (glibc 2.35)

### Maintenance

- **deps:** bump the actions group across 1 directory with 3 updates (#3)

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.3...v0.1.4

## [0.1.3] - 2026-12-24

### Fixed

- **media:** avoid skipping frames when seeking on exact boundaries

### Maintenance

- **release:** add optional code signing and notarization for all platforms

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.2...v0.1.3

## [0.1.2] - 2026-12-24

### Maintenance

- **release:** package macOS binaries as .dmg with install helper

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.1...v0.1.2

## [0.1.1] - 2026-12-24

### Documentation

- update repository links to sabine33/MotionRust

**Full Changelog**: https://github.com/sabine33/MotionRust/compare/v0.1.0...v0.1.1

## [0.1.0] - 2026-12-24

### Added

- Declarative **MotionScript** language (YAML or JSON, schema `motionrust/v1`)
  with schema validation, units, palettes, defaults, inheritance,
  components/instances, includes and project variables.
- Deterministic animation engine: tweens, keyframes, easing curves (including
  cubic-bezier, steps and spring), repeats, yoyo, expressions and a full scripting
  language (`let`, blocks, `if/else`, user functions, deterministic noise/hash).
- Timeline engine with tracks, clips, trims, speed/reverse, loop modes, freeze
  frames, time remapping, markers, events and nested compositions.
- Pure-CPU 2×2 SSAA software renderer for vector shapes, SVG documents, paths,
  gradients, patterns, strokes, text layout/typography, images, sprites and
  sprite state machines.
- Compositing pipeline with 14 blend modes and an effect stack (blur, glow,
  shadows, rim light, color grade, grain, chromatic aberration, distortions and more).
- Character rigs with bones, forward kinematics, two-bone IK, weighted meshes,
  expression/viseme channels, sprite rigs and automatic audio-driven lip-sync.
- 2D physics via Rapier: rigid bodies, joints, springs, particles, flocking,
  ropes, cloth, noise fields and Catmull-Rom paths.
- Media pipeline for video/audio clips with FFmpeg/ffprobe, ducking, mixing and
  AAC muxing, plus an in-process pure-Rust AV1/H.264 MP4 encoder included in the
  default build.
- CLI commands: `check`, `frame`, `render`, `snapshot`, `keyframes`, `lint`,
  `preview`, `docs`, `doctor`, `catalog`, `add`, `info`, `assets`, including
  batch rendering and project variables.
- Built-in block library (`blocks/`) and runnable examples for
  graphics/typography, character physics, talking head and a full-schema
  reference project.
- Public-release tooling: CI, automated semantic versioning/changelog generation,
  and cross-platform binary release workflow for Linux, macOS and Windows.

[Unreleased]: https://github.com/sabine33/MotionRust/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/sabine33/MotionRust/releases/tag/v0.2.0
[0.1.6]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.6
[0.1.5]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.5
[0.1.4]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.4
[0.1.3]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.3
[0.1.2]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.2
[0.1.1]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.1
[0.1.0]: https://github.com/sabine33/MotionRust/releases/tag/v0.1.0
