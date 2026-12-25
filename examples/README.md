# MotionRust Examples

## Showcase films

Five original films, each rendered from a single MotionScript file: four 8-second 2D shorts with original synthesized scores in [`showcase/`](showcase/), plus the 10-second native 3D **Solar System** in [`3d-solar-system/`](3d-solar-system/). Click a poster to watch them on [motionrust.pages.dev](https://motionrust.pages.dev/#examples).

<table width="100%">
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-lumen"><img src="../docs/assets/showcase-lumen.jpg" alt="Lumen — gradient silk ribbons, a glowing eclipse orb and serif typography" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-lumen"><strong>▶ Lumen</strong></a> — gradient light, blend modes &amp; serif type
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-orbital"><img src="../docs/assets/showcase-orbital.jpg" alt="Orbital — a procedural space flyby with a ringed gas giant, moon and comet" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-orbital"><strong>▶ Orbital</strong></a> — a procedural space flyby
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-afterglow"><img src="../docs/assets/showcase-afterglow.jpg" alt="Afterglow — a synthwave sunset drive with a striped sun, palms, perspective grid and glowing sports car" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-afterglow"><strong>▶ Afterglow</strong></a> — outrun sun, scrolling grid &amp; vector car
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-wander"><img src="../docs/assets/showcase-wander.jpg" alt="Wander — a paper-cut travel postcard with mountains, hot-air balloon and a paper plane leaving a dotted trail" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-wander"><strong>▶ Wander</strong></a> — a paper-cut parallax postcard
    </td>
  </tr>
  <tr>
    <td colspan="2" width="100%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-solar-system"><img src="../docs/assets/showcase-solar-system.jpg" alt="The Solar System — a native 3D orrery with the Sun, eight planets, moons, Saturn's rings and orbit guides" width="62%"></a><br>
      <a href="https://motionrust.pages.dev/#film-solar-system"><strong>▶ The Solar System</strong></a> — native CPU 3D: procedural planets, point-light Sun, Saturn's rings, starfield, bloom
    </td>
  </tr>
</table>

<p align="center"><strong><a href="https://motionrust.pages.dev/#examples">▶ Watch all five films at motionrust.pages.dev</a></strong></p>

## Bundled feature examples

Five additional self-contained, runnable MotionScript projects cover individual subsystems. Every asset they need (fonts, audio, placeholder media) is committed — a fresh clone can validate and render any of them.

| Example | What it demonstrates | Start command |
| :-- | :-- | :-- |
| [`graphics-typography`](graphics-typography/) | Shapes, gradients, patterns, SVG, paths, trim/morph, strokes, rich text, text-on-path, font registry | `motionrust check examples/graphics-typography/video.yaml` |
| [`character-physics`](character-physics/) | Character rigs, IK, sprite atlas, Rapier rigid bodies/joints, particles, flocking, rope, cloth | `motionrust check examples/character-physics/video.yaml` |
| [`talking-head`](talking-head/) | Skinned face built from paths/meshes, automatic lip-sync from `voiceover.wav`, audio-reactive eyebrows, subtitles | `motionrust check examples/talking-head/talking_head.yaml` |
| [`full-schema`](full-schema/) | A single strict-valid project touching the **entire** `motionrust/v1` schema (including native 3D) | `motionrust check examples/full-schema/video.yaml` |
| [`3d-solar-system`](3d-solar-system/) | Native CPU 3D: procedural Sun, eight planets, moons, Saturn's rings, orbit guides, starfield, bloom; four compositions | `motionrust check examples/3d-solar-system/video.yaml` |

## Render previews and videos

```bash
# Showcase films (picture + original score; FFmpeg muxes audio)
motionrust check  examples/showcase/lumen/video.yaml
motionrust render examples/showcase/lumen/video.yaml --timeline film --output out/lumen --mp4 --codec h264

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

