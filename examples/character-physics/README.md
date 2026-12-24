# Integrated Phase 1–8 Showcase

This project exercises the engine as a complete render pipeline:

- Graphics: vector shapes, typography, gradients, object transforms and keyframed opacity.
- Assets: imported PNG image plus a sprite atlas shared by the character rig.
- Compositing: ordered composition effect stack (hue/saturation, vignette and grain), layer blending.
- Timeline: a five-second timeline clip drives the composition.
- Characters: hierarchical bones, FK, two-bone IK, sprite animation, mesh skinning, state transitions/crossfades, movement/jump controller, follow/look-at, expression and viseme.
- Physics: Rapier rigid bodies and joints, spring forces, bouncing body, sparks and rising smoke, particle/collider collisions, coherent noise, flocking, rope, cloth and procedural path.
- Rendering: deterministic fixed-step simulation with resumable physics checkpoints; the timeline renders to MP4 and PNG frames.

Run locally:

```bash
cargo run -- check examples/character-physics/video.yaml
cargo run -- frame examples/character-physics/video.yaml --time 2.5s --output showcase.png
cargo run -- render examples/character-physics/video.yaml --output artifacts/character-physics --mp4
```

CI validates this project and renders a preview frame, available as the `motionrust-preview-frames` GitHub Actions artifact.
