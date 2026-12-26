# MotionRust Showcase — four 8-second films, one YAML file each (+ native 3D)

Four original shorts built to exercise the upper end of MotionScript: procedural
typography, layered compositing, math-driven motion, camera moves, vector
illustration and a synthesized score. They power the showcase strip on
[motionrust.pages.dev](https://motionrust.pages.dev/#examples) alongside the
10-second native CPU 3D **Solar System** film in
[`../3d-solar-system/`](../3d-solar-system/).

Every film is a single 1280×720, 30 fps, 8-second composition plus a `film`
timeline that mixes its score. There is no footage and no bitmap artwork — only
`path`, `circle`, `ellipse`, `rect`, `text`, gradients, blend modes, effects
and expressions.

<table width="100%">
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-lumen"><img src="../../docs/assets/showcase-lumen.jpg" alt="Lumen — gradient silk ribbons, a glowing eclipse orb and serif typography" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-lumen"><strong>▶ Lumen</strong></a> — gradient light, blend modes &amp; serif type
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-orbital"><img src="../../docs/assets/showcase-orbital.jpg" alt="Orbital — a procedural space flyby with a ringed gas giant, moon and comet" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-orbital"><strong>▶ Orbital</strong></a> — a procedural space flyby
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-afterglow"><img src="../../docs/assets/showcase-afterglow.jpg" alt="Afterglow — a synthwave sunset drive with a striped sun, palms, perspective grid and glowing sports car" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-afterglow"><strong>▶ Afterglow</strong></a> — outrun sun, scrolling grid &amp; vector car
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-wander"><img src="../../docs/assets/showcase-wander.jpg" alt="Wander — a paper-cut travel postcard with mountains, hot-air balloon and a paper plane leaving a dotted trail" width="100%"></a><br>
      <a href="https://motionrust.pages.dev/#film-wander"><strong>▶ Wander</strong></a> — a paper-cut parallax postcard
    </td>
  </tr>
</table>

<p align="center"><strong><a href="https://motionrust.pages.dev/#examples">▶ Watch all five films at motionrust.pages.dev</a></strong> — click any poster to open its player.</p>

| # | Film | Folder | What it shows |
| :-: | :-- | :-- | :-- |
| 01 | **Lumen** — a study in light & motion | [`lumen/`](lumen/) | Gradient "silk" bands, screen-blended atmosphere, a glossy eclipse orb with orbital rings, serif character reveals, camera push, chromatic aberration + grain, an eased bezier satellite |
| 02 | **Orbital** — a procedural flyby | [`orbital/`](orbital/) | 160 twinkling stars, nebula glows, mapped orbits, a banded ringed gas giant cut from circle geometry, a moon and comet driven by trig expressions, HUD callouts, layered gradient scrims |
| 03 | **Afterglow** — outrun the ordinary | [`afterglow/`](afterglow/) | A striped outrun sun, layered mountain ranges, cut-out palms, a 25-line perspective grid scrolling on `fract()`, a hand-built rear-view sports car with glowing tail lamps, chromatic display type |
| 04 | **Wander** — a paper-cut postcard | [`wander/`](wander/) | A sunlit four-depth parallax valley: snow-capped ranges, sage hill, river, 17 pines, hatching hiker, hot-air balloon, clouds, birds, and a paper plane flying a two-segment Bézier with a dotted trail |
| 05 | **The Solar System** — native 3D orrery (10s, silent) | [`../3d-solar-system/`](../3d-solar-system/) | Perspective 3D camera, z-buffered procedural planets, Sun, moons, Saturn rings, orbit guides, starfield/nebula, bloom, ACES tone mapping and 2D overlays |

## Render any film

From the repository root (FFmpeg and FFprobe on `PATH` for the audio mux):

```bash
# Validate
motionrust check examples/showcase/orbital/video.yaml
motionrust lint  examples/showcase/orbital/video.yaml

# Review stills
motionrust snapshot examples/showcase/orbital/video.yaml \
  --composition main --at "1.2s,3.2s,5.2s,6.8s" --output out/orbital-snaps

# Picture only (pure-Rust H.264 encoder, no FFmpeg needed)
motionrust render examples/showcase/orbital/video.yaml --composition main \
  --output out/orbital --mp4

# Picture + original score (FFmpeg muxes the mixed WAV into final_with_audio.mp4)
motionrust render examples/showcase/orbital/video.yaml --timeline film \
  --output out/orbital --mp4
```

The timeline command writes `final.mp4`, `audio_mix.wav` and
`final_with_audio.mp4` into the output directory. H.264 is the default; use
`--codec av1` with a `--features av1` build for AV1 instead.

## Regenerating the projects and scores

The committed `video.yaml` files are generated, readable and safe to edit by
hand; the generators exist so the math-heavy sections (starfields, grid lines,
snow caps, pine tiers, trail dots) are reproducible.

```bash
# Rebuild the MotionScript YAML for each film
python3 examples/showcase/lumen/generate.py
python3 examples/showcase/orbital/generate.py
python3 examples/showcase/afterglow/generate.py
python3 examples/showcase/wander/generate.py

# Rebuild all four original scores (NumPy + stdlib wave only)
python3 examples/showcase/make_soundtracks.py
```

The scores are fully synthesized: 120 BPM ambient (`lumen.wav`), 90 BPM
cinematic drone (`orbital.wav`), 120 BPM four-on-the-floor synthwave
(`afterglow.wav`) and a 90 BPM 3/4 waltz (`wander.wav`). They are mixed by the
engine's timeline audio path and muxed with FFmpeg.

## Fonts

The showcase uses static instances of open fonts from Google Fonts, each
under the SIL Open Font License (license texts live beside the files in
[`assets/fonts/`](assets/fonts/)):

- **Instrument Serif** (Regular, Italic) — Lumen, Wander
- **Space Grotesk** (Medium) — body copy
- **Space Mono** (Regular, Bold) — metadata and HUD labels
- **Unbounded** (ExtraBold) — Orbital, Afterglow display type

The fonts were instanced from the upstream variable fonts with `fontTools`.

## Design notes

- **Lumen** is 45 KB of YAML; almost everything is a radial or linear gradient
  with alpha stops. The orb, halo and satellite are circles, ellipses and
  gradient rings — no blur or bitmap textures. Its ribbons are closed cubic
  Bézier bands generated by `silk_band()` in `lumen/generate.py`.
- **Orbital** demonstrates expressions as a tiny scene graph: each orbiting
  body is an `x`/`y` expression using `sin`, `cos` and `rad`, while the giant's
  atmosphere uses chord-cut paths (`lens_band()`) and half-ellipse arcs so the
  rings pass both behind and in front of the planet.
- **Afterglow** uses no images or sprites. The sun's stripes are sky-coloured
  rects cut into the disc; the grid's horizontal lines each loop independently
  on `fract(time/T + phase)`; the car, lamps, spoiler and plate are local-space
  vector objects inside one bob/roll group.
- **Wander** layers four groups with different `ease_in_out` x-travel for true
  parallax, independent of the composition camera. The plane's position and
  heading are evaluated from one piecewise cubic Bézier and its derivative:
  `atan2(dy, dx) * 180 / pi`.
