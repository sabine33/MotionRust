---
name: motionrust-video
description: >-
  Create, edit, validate, debug and render videos with MotionRust and its
  declarative MotionScript format (YAML or JSON, schema motionrust/v1). Use
  whenever a task involves making a MotionRust or MotionScript video,
  animation, motion graphic, explainer, promo, title card, character or
  physics scene, or when working with a `video.yaml` / `video.json` /
  `*.motion.yaml` project, the `motionrust` CLI, timelines, compositions,
  sprite sheets, rigs, Rapier physics scenes, project variables/batch
  renders, the composition camera, native 3D scenes (mesh, light, perspective
  camera, procedural materials), snapshot/lint/keyframes/preview, or the
  built-in block library (catalog/add), or rendering PNG frames / MP4 from
  MotionRust. Trigger on "motionrust", "motionscript", "motionrust/v1",
  "motionrust render", "render a video from YAML", "animate this in Rust",
  "motionrust preview", "motionrust lint", "project variables", "render
  --batch", "block library", "3D scene", "mesh", "perspective camera", or a
  request to fix diagnostic codes like E002 / E050 / E090 / E110 / E111 /
  E112 / E113.
---

# MotionRust video creation

MotionRust is a **pure-Rust declarative video renderer**. You write one
MotionScript file (YAML or JSON); the engine compiles it to typed IR, evaluates
it at a timestamp, and rasterizes with a CPU software renderer. There is no
GPU path, no browser, and no imperative draw code.

```
video.yaml|json → includes merge → ${var} substitution → validate schema motionrust/v1
                → CompiledProject → evaluate(t) → RGBA raster (2×2 SSAA)
                → optional native 3D pass (z-buffer, lights, sky, bloom)
                → camera view → effects → PNG frames | AV1-MP4
```

Everything is deterministic: identical input → identical frames.

## Showcase

Five films, each built from a single MotionScript file — four 8-second 2D shorts in [`examples/showcase/`](https://github.com/sabine33/MotionRust/tree/main/examples/showcase) (`lumen`, `orbital`, `afterglow`, `wander`) with generators, fonts and original scores, plus the 10-second native 3D **The Solar System** in [`examples/3d-solar-system/`](https://github.com/sabine33/MotionRust/tree/main/examples/3d-solar-system). Click a poster to watch on [motionrust.pages.dev](https://motionrust.pages.dev/#examples).

<table width="100%">
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-lumen"><img src="https://github.com/sabine33/MotionRust/raw/main/docs/assets/showcase-lumen.jpg" alt="Lumen — gradient silk ribbons, a glowing eclipse orb and serif typography" width="100%"></a>
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-orbital"><img src="https://github.com/sabine33/MotionRust/raw/main/docs/assets/showcase-orbital.jpg" alt="Orbital — a procedural space flyby with a ringed gas giant, moon and comet" width="100%"></a>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-afterglow"><img src="https://github.com/sabine33/MotionRust/raw/main/docs/assets/showcase-afterglow.jpg" alt="Afterglow — a synthwave sunset drive with a striped sun, palms, perspective grid and glowing sports car" width="100%"></a>
    </td>
    <td width="50%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-wander"><img src="https://github.com/sabine33/MotionRust/raw/main/docs/assets/showcase-wander.jpg" alt="Wander — a paper-cut travel postcard with mountains, hot-air balloon and a paper plane leaving a dotted trail" width="100%"></a>
    </td>
  </tr>
  <tr>
    <td colspan="2" width="100%" valign="top" align="center">
      <a href="https://motionrust.pages.dev/#film-solar-system"><img src="https://github.com/sabine33/MotionRust/raw/main/docs/assets/showcase-solar-system.jpg" alt="The Solar System — native 3D orrery with the Sun, eight planets, moons, Saturn's rings and orbit guides" width="62%"></a>
    </td>
  </tr>
</table>

**You almost never need the Rust source.** This skill plus its references
contain the whole language. Study the syntax **once, narrowly** — open only
the sections your plan needs, and grep headings rather than reading files
whole:

1. this file (plan-first workflow + rules that prevent wasted renders)
2. `references/cheatsheet.md` — compact grammar, every field, every default
3. `references/cookbook.md` — copy-paste recipes that were actually rendered
4. `references/troubleshooting.md` — diagnostics, blank frames, gotchas
5. `references/advanced.md` — characters, physics, media/audio, JSON, `includes:`,
   variables/batch, camera, blocks, lint/preview internals

**Single-file full-schema sample:** read
`references/full-schema-example.yaml` first — it is a strict-valid MotionScript
project demonstrating the entire schema (variables, includes, components/blocks,
characters, physics, every object type/style/animation/effect, camera,
audio_react, media metadata, timeline clips). The runnable copy with
placeholder assets lives at `examples/full-schema/video.yaml` in the MotionRust repo root.

For the canonical field reference the repo ships
`docs/schema.md`; the narrative build guide is
`docs/motionscript-guide.md`. The repo also ships `blocks/*.yaml` and
`examples/*`.
Every project command accepts repeatable `--var name=value` overrides; for
anything new, prefer `motionrust docs <topic>` (built into the binary).

---

## 1. Locate the engine and build once

```bash
cd <path-to-MotionRust-repo>

export PATH="$HOME/.cargo/bin:$PATH"      # cargo may be missing in non-interactive shells

cargo build --release                      # full build (includes in-process MP4)
cargo build --release --no-default-features # PNG-only build (fast)
```

Binary: `target/release/motionrust`.

The five bundled examples (`examples/graphics-typography`,
`examples/character-physics`, `examples/talking-head`, `examples/full-schema`,
`examples/3d-solar-system`) are self-contained: their fonts, audio and
placeholder media are committed.

Decide up front whether you need `--mp4`:

* PNG frames only → `--no-default-features` is enough.
* MP4 → the default build includes the `video` feature. If built with
  `--no-default-features`, `--mp4` fails with
  `--mp4 requires the 'video' feature: ...`.
* Audio in the MP4 → **FFmpeg must be on PATH** (`ffmpeg`, `ffprobe`). The
  silent video is still encoded in-process; the audio mux is FFmpeg.

Check FFmpeg availability before promising audio:

```bash
command -v ffmpeg && command -v ffprobe
```

---

## 2. The CLI contract

```
motionrust check   PROJECT [--strict|--permissive] [--var k=v ...]
motionrust info    PROJECT [--var k=v ...]
motionrust assets  PROJECT [--var k=v ...]
motionrust frame   PROJECT [--composition ID | --timeline ID] [--time 1.5s] [--output out.png]
motionrust render  PROJECT [--composition ID | --timeline ID] [--output DIR] [--mp4]
                   [--quality 0..10] [--speed 0..10] [--var k=v ...]
                   [--batch rows.json [--output "out/{name}.mp4"]]
motionrust snapshot PROJECT [--composition ID | --timeline ID]
                   [--at "0,1.5s,3s" | --range START,END --samples N]
                   [--output DIR] [--format png|jpg] [--json] [--var k=v ...]
motionrust keyframes PROJECT [--composition ID | --timeline ID]
                   [--json] [--render] [--output DIR]
motionrust lint    PROJECT [--composition ID | --timeline ID] [--json] [--strict]
motionrust preview PROJECT [--composition ID | --timeline ID]
                   [--host 127.0.0.1] [--port 4173] [--var k=v ...]
motionrust docs    [TOPIC]        # schema guide expressions variables camera lint
                                  # preview blocks
motionrust doctor  [PROJECT] [--json]
motionrust catalog [--query TEXT] [--tag TAG] [--json]
motionrust add     BLOCK [--output FILE]
```

Verified behaviour:

* `check` prints `OK: <name> (<n> compositions, <m> timelines, <k> assets)` and
  exits non-zero on errors. Warnings alone still print `OK`.
* `info` prints canvas, fps, timebase, duration, resolved variables (when any)
  and a per-composition / per-timeline summary — the fastest way to confirm
  what you wrote. Compositions with a camera print `, camera`.
* `assets` tabulates id, kind, preload, src and resolved path; missing files
  are marked `(MISSING)`.
* `frame --output` is a **file**; `render --output` is a **directory**
  (default `<project dir>/output`). `render` writes `frame_000000.png`, …
* `render --timeline` writes only `work_area` frames.
* `--composition` and `--timeline` are mutually exclusive.
* `--mp4` on a timeline *with audio* additionally writes `audio_mix.wav` and
  `final_with_audio.mp4`. Ship `final_with_audio.mp4`, not `final.mp4`, when
  sound matters.
* `--mp4` needs **even** width/height (AV1 4:2:0).
* Time values: `0`, `1.5s`, `500ms`, `1.5m`, `90f`, `90frames`; bare number =
  seconds.
* **`--var name=value`** overrides top-level `variables:` defaults (repeatable).
* **`render --batch rows.json`** renders one variant per JSON row (array of
  objects, or `{"rows": [...]}`). `name`/`id` (or the 1-based index) names the
  output; `--output` may be a `{key}` template (`renders/{name}.mp4`) or a
  directory; without it outputs go to `<project>/output/batch/`. Row values win
  over `--var`.
* **`snapshot`** writes review frames into `--output` (default
  `<project>/.motionrust/snapshots`) named `snapshot_<label>_<idx>_t<secs>.png`;
  defaults to 5 times (0, 25%, 50%, 75%, last frame) when neither `--at` nor
  `--range` is given. Use it instead of hand-running `frame` many times.
* **`lint`** audits the compiled project (missing assets, static scenes,
  off-screen objects, text overflow, 80% title-safe, WCAG contrast on
  text-only scenes, clip overlap). Exit code is non-zero with errors; `--strict`
  also fails on warnings. See `motionrust docs lint` for codes.
* **`preview`** serves a viewer at `http://<host>:<port>/` with scrubber,
  play/pause (Space), frame step (←/→), view selector, `/meta` JSON, and
  `/frame?t=1.5&composition=main&format=jpg|png&scale=0.75`. Frames render on
  demand through the same deterministic CPU renderer; the project is compiled
  once at startup, so restart after editing files. It blocks — run it in the
  background, never in a script that must finish.
* **`keyframes`** lists keyframe times per composition/object/property
  (`comp/object .property: 0.000s, 0.500s, …`); expression-only tracks with a
  synthetic long endpoint are skipped. `--render` writes frames at the unique
  times into `--output` (default `.motionrust/keyframes`).
* **`catalog`** lists the built-in blocks (`blocks/*.yaml` in the engine repo);
  **`add <block>`** writes one to `blocks/<id>.yaml` (or `--output`) for
  `includes:`. See §9b.
* **`docs [topic]`** prints built-in docs; **`doctor [PROJECT]`** checks the
  version, `video` feature, FFmpeg/FFprobe on PATH and (optionally) whether a
  project compiles.

`--quality` (higher = smaller/slower) and `--speed` (higher = faster) are
rav1e presets, both default `8`.

---

## 3. Plan first, write once, verify once (token-lean workflow)

**Default flow — do not skip planning, do not loop on renders:**

```
clarify missing essentials (format!)  → study syntax once  → research only if needed
  → write a detailed scene plan  → write the complete file in ONE pass
  → check + lint                 → fix all reported errors in ONE pass
  → snapshot at 2–3 times ONCE   → targeted fix only if visibly broken
  → render --mp4 ONCE            → verify output
```

### 3.1 Ask before guessing (one short question round)

If the user did **not** specify the video format, **ask before planning**:
horizontal 16:9, vertical 9:16, or square 1:1. Also ask once for any other
missing essential — duration, tone/style, brand colours, narration/music,
output path — grouped in a single question, not one message per item.
Default resolutions: horizontal `1920×1080`, vertical `1080×1920`, square
`1080×1080` (width/height must be even for `--mp4`). Do not assume vertical
or horizontal and re-render later. If the user already gave the format (or
says "use your judgement"), proceed without asking.

### 3.2 Study MotionScript syntax once, not repeatedly

Before writing, read only what the task needs — one pass:

1. this `SKILL.md` (already loaded);
2. the relevant parts of `references/cheatsheet.md` for the object types,
   animations, effects and camera you plan to use;
3. one matching recipe from `references/cookbook.md` if the scene has a
   known pattern (title, particles, character, 3D, timeline);
4. `references/troubleshooting.md` only if a diagnostic fires.

Use `grep` on headings / `motionrust docs <topic>` for narrow lookups instead
of reading whole reference files. **Do not read Rust source, docs/schema.md
or all references "just in case"** — the skill is sufficient.

### 3.3 Research with web search when it improves the video

Use web search (a few targeted queries, then stop) when the video needs
current or factual material: news, statistics, product/API facts, dates,
quotes, people/company info, or visual/content references. Verify claims and
never invent numbers or citations; borrow structure, not copyrighted text or
assets. Skip research for purely creative/abstract briefs.

### 3.4 Write a detailed plan before writing YAML

Spend tokens on a concrete plan, then transcribe it — this is what prevents
rewrite cycles. Keep the plan compact (one screen), covering:

- deliverable: path, aspect/resolution, fps, duration, background, whether
  audio/narration is needed;
- scene/timeline table: composition id, start, duration, purpose, on-screen
  copy (final wording), parcel for every text line;
- layout: positions/sizes for the main elements, safe margins (stay inside
  the title-safe area), layers and z-order;
- palette + typography: hex colours, font asset and sizes;
- motion: per element `from`/`to` or keyframes with exact `start`, `duration`,
  `easing`; camera/effects settings;
- assets: every `assets:` entry with its real file path (verify files exist).

Sanity-check the plan against the language rules you just studied: every
effect parameter supplied, valid easing names, object required fields,
durations fit the composition length, timeline clips cover the runtime.

### 3.5 Write the complete project in one pass

Write the full `video.yaml`/`video.json` in a single write based on the plan —
all scenes, objects, animations and assets. No placeholder comments, no
"add later" TODOs, no stub-and-patch. For variants use `variables:` +
`${name}` and `render --batch rows.json`; for repeated UI use `components:` or
`includes:` instead of duplicating.

### 3.6 Validate and fix once

```bash
motionrust check PROJECT          # milliseconds — must exit 0
motionrust lint  PROJECT          # layout/contrast/static/asset audit
```

Read all diagnostics, fix **every** reported error in one edit pass, and
re-check. Warnings are optional unless `--strict`. If a diagnostic is unclear,
look up its code in `references/troubleshooting.md` — do not guess-and-retest.
Target: at most 1–2 check cycles; if you need more, stop and re-read the
relevant cheatsheet section for the specific field.

### 3.7 Review once, then render

Render **one** `snapshot --at "<early>,<middle>,<late>"` review command (or
one `frame` at 40–60 % of duration). Judge composition from a middle frame,
since `t=0` is often empty. Only make a targeted edit if something is clearly
broken or off-screen — do **not** iterate on tiny aesthetic tweaks, re-render
after every change, or run multiple snapshot rounds. When it is acceptable,
render once and finish:

```bash
motionrust render PROJECT --output out --mp4
```

`preview` (blocking live viewer) is optional, not part of the default loop.
For multi-variant deliverables, render every row via `variables:` +
`render --batch rows.json` in one command.

### Token & time discipline (hard rules)

- **Ask format first** — never re-render because you guessed horizontal vs vertical.
- **Plan in words, then write once** — one complete file beats many small edits.
- **Render to judge only once** — `check`/`lint` are cheap, renders are not.
- **Never read the whole reference set or Rust source** — targeted grep/lookup only.
- **No speculative rebuilds**: only run `cargo build` if the binary is missing.
- **Stop when it is good**; do not polish indefinitely unless asked.

### If you cannot see images

Measure them. This is a reliable substitute for looking:

```bash
python3 - <<'PY'
from PIL import Image
import numpy as np
im = np.asarray(Image.open('/tmp/frame.png').convert('RGB')).astype(int)
mask = im.sum(2) > 60
ys, xs = np.where(mask)
if mask.sum() == 0:
    print('BLANK FRAME — nothing drew')
else:
    print('bbox y', ys.min(), ys.max(), 'x', xs.min(), xs.max(), 'px', mask.sum())
    h, w = im.shape[:2]
    print('centre colour', im[h//2, w//2])
# coarse ASCII view (72x28) to see composition
small = np.asarray(Image.fromarray(im.astype('uint8')).convert('L').resize((72, 28)))
chars = ' .:-=+*#%@'
for row in small:
    print(''.join(chars[min(9, v * 10 // 256)] for v in row))
PY
```

Interpretation:

| Symptom | Most likely cause |
| :-- | :-- |
| blank | text with no font; `visible: false`; layer `opacity: 0`; object off-canvas; clip not covering the time |
| bbox smaller than expected | `size` missing (shapes default to 160×100) |
| object at wrong place | `anchor` ≠ what you assumed, or you animated `x` in world space on a child |
| blocky pixels | `pixelate` effect, or canvas smaller than content |
| soft/dark edges | heavy `gaussian_blur` radius or `vignette` |

---

## 4. Scaffold a project

```
my-video/
  video.yaml            # entrypoint (or video.json)
  assets/
    font.ttf
    plate.jpg
    voice.wav
  output/               # generated by `render`
```

Minimal valid project — every block here is required unless marked:

```yaml
schema: motionrust/v1          # REQUIRED
validation: strict             # optional: strict (default) | permissive
default_composition: main      # optional: defaults to the first

project:
  name: "My Video"             # REQUIRED, non-empty
  settings:                    # REQUIRED
    width: 1280                # > 0
    height: 720                # > 0 (even for --mp4)
    fps: 30                    # > 0
    duration: 6s               # REQUIRED
    background: "#0b1020"

compositions:                  # REQUIRED, ≥ 1
  - id: main
    layers:                    # REQUIRED: every object lives inside a layer
      - id: content
        objects:               # the scene
          - {id: dot, type: circle, position: [100, 100], size: [40, 40],
             style: {fill: "#38bdf8"}}
```

Verify immediately:

```bash
./target/release/motionrust check my-video/video.yaml
```

---

## 5. Non-negotiable coordinate rules

* Origin `(0,0)` = **top-left**. **+y is down.**
* `position: [x, y]` places the object's **`anchor`**, not its corner.
  Default anchor is `top-left`; `anchor: center` is the common surprise
  (`position: [w/2, h/2]` centres an object).
* `size: [w, h]` is local pixels. Shapes without `size` default to `160×100`.
* `rotation` spins around `pivot`, which defaults to the **anchor**.
  Verified: `anchor: top-left` + `rotation: 90` swings the box out to the left
  of `position`; add `pivot: center` to spin it in place.
* `scale` multiplies **around `pivot`**; it does not change `size` or the
  layout of siblings.
* **A group's `scale` scales each child's size but does not scale the child's
  offsets from the group.** It is *not* a camera zoom — use the composition
  `camera:` (§9b) for whole-scene pan/zoom/roll, or the expression recipe in
  `references/cookbook.md` §24 for per-object zoom; group **position** moves
  children rigidly, so pans are safe.
* Children are positioned in the **parent's local space**, inherit the
  parent's animated position/rotation, and are scaled by it.
* Layers draw in ascending `order`; objects draw in declaration order.

---

## 6. What to reach for

| Need | Use |
| :-- | :-- |
| solid/gradient panel | `rect` / `rounded-rect` + `style.fill` / `style.gradient` |
| logo, icon, organic shape | `path` with SVG data, `svg` from a file |
| photographic background | `image` with `asset:` (PNG/JPEG/WebP/GIF) |
| sparkle, dust, lace, texture | many small `path`/`ellipse` objects with staggered `animations` |
| light shafts / fog | `ellipse` + radial gradient + `blend_mode: screen` + soft `gaussian_blur` |
| grain / vignette / bloom | composition `effects:` |
| reveal text | `text` + `text_reveal` |
| curved text | `text` + `text_path` |
| morphing shape | `path` animation with keyframed SVG strings |
| walking sprite | `sprite` + `sprite_states` + `transitions` |
| reusable badge/card | `components:` + `type: instance` |
| ready-made title/lower third/stat/caption/CTA | `motionrust catalog`, `add`, then `includes:` + `instance` (§9b) |
| whole-scene pan / zoom / roll | composition `camera:` with `animate:` tracks (§9b) |
| template variants over rows | `variables:` + `${name}` + `render --batch rows.json` (§9b) |
| procedural logic / helpers | `expression:` scripts with `let`, `fn`, `if/else`, `hash`, `noise2` (§7) |
| cut scenes together | `timelines:` with one clip per composition |
| talking character | `characters:` rig + `lip_sync` (needs FFmpeg) |
| bouncing/scattering objects | `physics:` |
| review frames / audits | `snapshot`, `lint`, `keyframes`, `preview` (§9b) |

More, with tested numbers: `references/cookbook.md`.

---

## 7. Animation in one page

```yaml
animations:
  # tween
  - {property: opacity, from: 0, to: 1, start: 0s, duration: 0.6s, easing: ease-out}

  # keyframes (times are seconds)
  - property: y
    start: 0s
    duration: 2s
    keyframes:
      - {time: 0s, value: 0, easing: ease-out}
      - {time: 1.2s, value: 180, easing: linear}
      - {time: 2s, value: 120}

  # loop forever, bounce
  - {property: rotation, from: -3, to: 3, start: 0s, duration: 3s, yoyo: true, repeat: infinite}

  # expression (procedural)
  - {property: x, start: 0, duration: 4s, expression: "80 + 40*sin(time*2)"}

  # expression script: let bindings, helpers, conditionals
  - property: opacity
    start: 0
    duration: 999s
    expression: |
      fn bump(x) = ease_out(clamp(x, 0, 1));
      let t0 = 0.4;
      if (time < t0) { 0 } else { bump((time - t0) / 0.5) }

  # preset
  - {preset: slide-in-left, start: 0s, duration: 0.7s, amount: 120}
```

Animatable: `x y position width height size scale scale.x scale.y scale.z
rotation rotation.x rotation.y rotation.z opacity fill color stroke
stroke_width anchor path`; camera properties are animatable inside
`camera.animate:` (see §9b).

Easings that exist: `linear`, `ease-in`, `ease-out`, `ease-in-out`,
`ease-in-cubic`, `ease-out-cubic`, `ease-in-out-cubic`, `smoothstep`,
`cubic-bezier(a,b,c,d)`, `step(n)`, `step-start`, `step-end`,
`discrete`/`hold`, `hermite`, `catmull-rom`, `spring`, `damped-oscillation`.

**Unknown easing names silently become `linear`.** Do not use names such as
`elastic-out`, `bounce-out`, `back-out`; fake overshoot with keyframes.

Presets: `fade-in fade-out slide-in-left slide-in-right slide-in-up
slide-in-down pop-in pulse spin bounce-in shake`.

**Scripting inside `expression:`** (all deterministic, evaluated per frame;
multi-line via YAML `|`):
* `let name = value;` local bindings inside `{ ... }` blocks; blocks are scoped
  and evaluate to their last expression.
* `if cond { a } else { b }`, `if (cond) a else b`, `else if`, and ternary
  `cond ? a : b`.
* `fn name(a, b) = expr;` user functions at the top of the script (recursion is
  bounded to depth 64 and a step budget; errors fall back to keyframes).
* New builtins: `asin acos atan atan2 sign fract trunc hypot dist exp2 log
  log10 log2 deg rad step remap clamp01 wrap pingpong mod ease_in ease_out
  ease_in_out hash hash2 rand noise2 fbm`; `min`/`max` accept 2+ args.
  `hash(x)`/`hash2(x,y)`/`rand(seed)` are deterministic PRNG in `[0,1)`;
  `noise2`/`fbm` are value noise in `[-1,1]`. Numbers support scientific
  notation (`1e-3`).

Not animatable (author statically): `clip_path`, `corner_radius`, `dash`,
`blend_mode`, per-object effect parameters, `text` content, `visible`,
object `gradient` paints (gradients on effects/text animate only through the
composition-level effect automation).

---

## 8. Effects

Two places, one catalogue.

```yaml
# composition-level, applied to the finished frame, parameters animatable
compositions:
  - id: main
    effects:
      - {type: vignette, amount: 0.35, radius: 0.48, softness: 0.45}
      - {type: grain, amount: 0.02, seed: 11}
      - type: gaussian_blur
        radius: 0
        animate:
          radius:
            - {time: 0.0, value: 0.0}
            - {time: 1.5, value: 5.0}

# per-object, isolated to that object, parameters static
- id: face
  type: path
  path: "M ..."
  effects:
    - {type: rim_light, angle_degrees: -140, width: 16, color: [255,246,232,255], intensity: 0.85}
```

**Every parameter of an effect is required.** Missing one is `E090`. Colours
in effects are `[r, g, b, a]` arrays, not hex.

| type | required fields |
| :-- | :-- |
| `gaussian_blur` | `radius` |
| `motion_blur` | `angle_degrees`, `distance`, `samples` (2..32) |
| `drop_shadow`, `inner_shadow` | `dx`, `dy`, `blur`, `color`, `opacity` |
| `glow` | `radius`, `color`, `intensity` |
| `hue_saturation` | `hue_degrees`, `saturation`, `brightness` |
| `exposure` | `stops` |
| `contrast` | `amount`, `pivot` |
| `vignette` | `amount`, `radius`, `softness` |
| `grain` | `amount`, `seed` |
| `pixelate` | `block_size` |
| `wave_distortion` | `amplitude`, `wavelength`, `phase`, `horizontal` |
| `chromatic_aberration` | `amount`, `angle_degrees` |
| `displacement_map` | `amount`, `seed` |
| `rim_light` | `angle_degrees`, `width`, `color`, `intensity` |
| `soft_shadow` | `dx`, `dy`, `blur`, `color`, `opacity` |
| `directional_fade` | `angle_degrees`, `span`, `color` |

Blend modes (objects, layers, tracks): `normal multiply screen overlay darken
lighten add subtract difference exclusion hard-light soft-light color-dodge
color-burn`.

---

## 9. Timelines (multi-scene films)

```yaml
default_timeline: film
timelines:
  - id: film
    duration: 12s
    timebase: "30"
    work_area: {start: 0s, end: 12s}
    tracks:
      - id: picture
        order: 0
        clips:
          - {id: s1, composition: intro, start: 0s, duration: 3s}
          - {id: s2, composition: body,  start: 3s, duration: 6s}
          - {id: s3, composition: outro, start: 9s, duration: 3s}
```

Clip sources: `composition:` (optionally `+ layer:`), `timeline:` (nested),
`asset:`, or `color:`. Timing controls: `start`, `duration` | `end`,
`offset`/`in_point`/`out_point`, `trim_start`/`trim_end`, `speed`/`time_scale`,
`reverse`, `loop_mode` + `loop_count`, `freeze_frame`, `freeze_ranges`,
`time_remap`.

```bash
./target/release/motionrust render film.yaml --timeline film --output out --mp4
```

Without `--timeline`/`--composition`, `render` uses `default_timeline` if
declared, otherwise `default_composition`.

---

## 9b. Variables, camera, blocks & QA tooling

### Project variables + batch render

```yaml
variables:                      # top-level; mapping or list form
  headline: "Roadmap 2027"
  accent: "#f59e0b"
  budget: 42
```

`${name}` is substituted in **every string scalar** after `includes:` merge and
before YAML parse — text, colours, asset paths, `expression:` strings, tween
`from`/`to` values. `$${name}` escapes to a literal `${name}`; unknown
placeholders are compile error `E110`. Override with `--var name=value`, or
render every row of a batch:

```bash
motionrust render video.yaml --batch rows.json --mp4 --output "renders/{name}.mp4"
# rows.json: [{"name":"a","headline":"Hello","accent":"#38bdf8"}, ...]
```

### Composition camera (2D + perspective 3D)

```yaml
compositions:
  - id: main
    camera:
      zoom: 1.1
      target: [640, 360]       # canvas point kept fixed (default center; alias: center)
      position: [0, 0]         # pan offset px (camera right → scene shifts left)
      rotation: 0              # roll degrees around target
      fov: 45                  # used by the 3D perspective camera; ignored in 2D
      animate:
        - {property: camera.zoom, from: 1.0, to: 1.35, start: 0s, duration: 4s, easing: ease-in-out}
        - {property: camera.position.x, from: 0, to: 120, start: 0s, duration: 5s, expression: "60 * sin(time)"}
        - {property: camera.rotation.z, from: -2, to: 2, start: 1s, duration: 3s, yoyo: true, repeat: infinite}
```

Animatable camera properties: `camera.zoom`, `camera.fov`,
`camera.position(.x/.y/.z)`, `camera.target(.x/.y/.z)`,
`camera.rotation(.x/.y/.z)`. The view transform is applied to the rendered
composition and to composition clips inside timelines; identity cameras are a
zero-cost no-op. Invalid zoom is `E111`. Declare the camera on the composition,
not inside a component instance.

**Native 3D (Phase 1 / Level 11 core):** add `projection: perspective` and a
3D camera (`position: [x,y,z]`, `target: [x,y,z]`, `rotation: [rx,ry,rz]`,
`near`, `far`, `sky: none|stars|space`, `bloom`, `exposure`, `ssaa`), then add
`type: mesh` objects (procedural `sphere`/`box`/`plane`/`torus`/`ring`/
`cylinder`/`cone`/`disc` or inline `vertices`/`faces`, with a procedural
`material.pattern`: `solid`, `noise`, `bands`, `earth`, `mars`, `rock`, `sun`,
`rings`) and `type: light` objects (`point`, `directional`, `ambient`). Mesh
transforms and animations accept 3 components (`position.x/y/z`,
`rotation.x/y/z`, `scale.x/y/z`). The 3D pass renders behind 2D overlays; 2D
objects are not depth-tested against 3D geometry. See `motionrust docs 3d`,
`docs/3d.md` and `examples/3d-solar-system/` for a complete solar system.

```yaml
camera:
  projection: perspective
  fov: 42
  position: [0, 220, 520]
  target: [0, 0, 0]
  sky: space
  bloom: 0.9
layers:
  - id: scene
    objects:
      - {id: key, type: light, position: [0, 0, 0],
         light: {kind: point, color: "#fff0d2", intensity: 2.5}}
      - id: sun
        type: mesh
        mesh: {primitive: sphere, radius: 24,
               material: {pattern: sun, emissive_strength: 1.6}}
```

### Built-in blocks

```bash
motionrust catalog --tag caption --json     # ids, params, YAML, usage
motionrust add lower-third --output blocks/lower-third.yaml
```

```yaml
includes:
  - path: "blocks/lower-third.yaml"
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: ident
            type: instance
            component: lower_third
            position: [64, 420]
            props: {name: "Maya Chen", role: "Motion Designer", accent: "#38bdf8", start: 1.6}
```

Blocks ship in `blocks/`: `title-card`, `lower-third`,
`stat-card`, `caption-pill`, `progress-bar`, `quote-card`, `cta-pill`,
`chapter-card`, `glow-orb`. Component `{{param}}` substitution covers text,
colours, paths, **and animation `expression:` strings / tween `from`/`to` /
keyframe values** — so blocks are parameterised by timing (`start`, `seconds`,
`value`, …) through expressions. **Text blocks need a project font**:
declare a font asset and set `project.settings.defaults.font: "@font"` (or set
`style.font` per object) or text is skipped. Blocks are sized for 960×540+;
on smaller canvases expect `lint` overflow/safe-area warnings.

### Review & QA

```bash
motionrust snapshot video.yaml --at "0,1.5s,3s" --json
motionrust snapshot video.yaml --range 0s,4s --samples 4 --output /tmp/snaps
motionrust keyframes video.yaml --render
motionrust lint video.yaml --json
motionrust preview video.yaml --port 4173   # blocks; open the printed URL
motionrust docs variables                    # built-in docs topics
motionrust doctor video.yaml
```

---

## 10. Verify before you claim success

Minimum evidence for a finished video (do this once, not in a loop):

1. `check` prints `OK:` with the expected composition/timeline counts.
2. `lint` has no errors (and you reviewed warnings); one snapshot command at
   early/middle/late was inspected or measured (middle frame is the judge).
3. `render` completed and the output exists with the expected size:

```bash
ls -la out/final_with_audio.mp4 out/final.mp4 2>/dev/null
python3 - <<'PY'
p='out/final_with_audio.mp4'
import os
d=open(p,'rb').read()
print('bytes', len(d), 'has moov', b'moov' in d, 'has av01', b'av01' in d)
PY
```

A non-trivial MP4 is more than a few hundred bytes and contains `moov`.

---

## 11. Reference index

| File | Contents |
| :-- | :-- |
| `references/cheatsheet.md` | grammar, units, every object/style/animation field, defaults, variables, camera, native 3D mesh/light/material, scripting, blocks, JSON shape, CLI |
| `references/cookbook.md` | tested recipes: title card, kinetic text, light shafts, particles, sprites, morph, film timeline, physics, character, media, camera, variables/batch, blocks, review loop |
| `references/troubleshooting.md` | diagnostic codes (`E110`–`E113` included) with fixes, lint findings, variables/batch/camera/3D/block pitfalls, blank frames, JSON/`includes` limitation, performance |
| `references/advanced.md` | components (animation templating), characters/rigs, physics, audio/video metadata, `audio_react`, includes, variables/batch, camera internals, tooling/QA, render performance |
| `references/full-schema-example.yaml` | **complete single-file schema sample** (all features; strict-valid; runnable copy in `examples/full-schema/`) |

Repo references (if the engine checkout is available):
`docs/schema.md` (field reference),
`docs/3d.md` (native 3D renderer guide),
`docs/motionscript-guide.md` (build guide),
`docs/ROADMAP.md` (capabilities and the Level 20 roadmap),
`blocks/*.yaml` (9 built-in block components),
`examples/*` (working projects).
