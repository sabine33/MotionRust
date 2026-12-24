# MotionRust Examples

Four self-contained, runnable MotionScript projects. Every asset they need
(fonts, audio, placeholder media) is committed — a fresh clone can validate
and render any of them.

| Example | What it demonstrates | Start command |
| :-- | :-- | :-- |
| [`graphics-typography`](graphics-typography/) | Shapes, gradients, patterns, SVG, paths, trim/morph, strokes, rich text, text-on-path, font registry | `motionrust check examples/graphics-typography/video.yaml` |
| [`character-physics`](character-physics/) | Character rigs, IK, sprite atlas, Rapier rigid bodies/joints, particles, flocking, rope, cloth | `motionrust check examples/character-physics/video.yaml` |
| [`talking-head`](talking-head/) | Skinned face built from paths/meshes, automatic lip-sync from `voiceover.wav`, audio-reactive eyebrows, subtitles | `motionrust check examples/talking-head/talking_head.yaml` |
| [`full-schema`](full-schema/) | A single strict-valid project touching the **entire** `motionrust/v2` schema | `motionrust check examples/full-schema/video.yaml` |

## Render previews and videos

```bash
# Graphics & typography (uses the "showcase" composition)
motionrust frame  examples/graphics-typography/video.yaml --composition showcase --time 2.5s --output graphics.png
motionrust render examples/graphics-typography/video.yaml --composition showcase --output out/graphics --mp4

# Character + physics
motionrust frame  examples/character-physics/video.yaml --time 2.8s --output character.png
motionrust render examples/character-physics/video.yaml --output out/character-physics --mp4

# Rigged talking head with lip-synced voiceover
motionrust frame  examples/talking-head/talking_head.yaml --timeline main --time 3.0s --output head.png
motionrust render examples/talking-head/talking_head.yaml --timeline main --output out/talking-head --mp4

# Full-schema reference (strict-valid; mostly for reading and checking)
motionrust check    examples/full-schema/video.yaml
motionrust snapshot examples/full-schema/video.yaml --at 1.2s --output out/snaps
motionrust lint     examples/full-schema/video.yaml
```

`--mp4` is built into the default binary. For audio muxing (`final_with_audio.mp4`)
make sure `ffmpeg` and `ffprobe` are on your `PATH`.

## More projects

The [`benchmark/`](../benchmark/) directory contains twelve additional benchmark
projects covering launch films, explainers, captions, data stories, vertical
social clips, slide decks, grade/effects, kinetic type, block showcases and
explicit capability-gap prototypes. Each has a README section in
[`benchmark/README.md`](../benchmark/README.md).
