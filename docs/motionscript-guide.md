# MotionScript Authoring Guide — build a video from scratch

This is the *task-oriented* companion to [`docs/schema.md`](schema.md). Read this
when you need to **produce a working MotionRust video without seeing the
source code**. `schema.md` is the reference (every field, every default);
this file is the recipe book: order of work, verified snippets, and the
gotchas that actually bite.

Everything here was executed against the shipped binary. Numbers (object
size, offsets, timing) are real.

---

> **Reference project:** every feature in this guide appears in one runnable,
> strict-valid file: `examples/full-schema/video.yaml` (copy:
> `docs/full-schema-example.yaml`). Read it alongside this guide.

## 0. The 60-second mental model

MotionRust is a **compiler + software renderer** for a declarative YAML/JSON
language called MotionScript. You never write draw calls.

```
 video.yaml vide.json ──►  parse (YAML / JSON)
                     ──►  include-merge (`includes:`)
                     ──►  validate schema `motionrust/v1`
                     ──►  compile to typed IR (CompiledProject)
                     ──►  evaluate a timestamp → object states
                     ──►  rasterize RGBA (software, 2×2 supersampled)
                     ──►  PNG frames  /  H.264-in-MP4 (in-process)
```

Key consequences:

* **Deterministic.** No randomness except explicit `seed:` / `noise()`.
  The same file renders identical frames every run, on every machine.
* **Push-based, no GPU.** Everything is CPU raster. Slow but portable.
* **Frames are addressed by time**, not by frame index (unless you write `150f`).
* **Unknown YAML keys are errors** in `strict` mode (`E002`). A typo silently
  doing nothing is impossible — which is good, and means you must spell
  fields exactly as documented.
* **Two entry formats:** `.yaml`/`.yml` and `.json`. Same schema, same output.
  The file extension picks the parser.

---

## 1. Get a binary (first thing an agent should do)

```bash
cd MotionRust

# Standard build — includes the pure-Rust H.264/MP4 encoder (`render --mp4`).
cargo build --release

# Optional AV1 encoder (`--codec av1`) — pulls in rav1e and needs NASM on x86_64.
cargo build --release --features av1
```

Binary: `target/release/motionrust`.

`cargo` may not be on PATH in non-interactive shells; use
`export PATH="$HOME/.cargo/bin:$PATH"` first. `--offline` works if the
registry cache is warm.

**Before writing any video, confirm the binary runs:**

```bash
./target/release/motionrust --help
```

If you only got the default build and later need `--mp4`, it fails with:

```
--mp4 requires the `video` feature: build with the default features (`cargo build --release`) or `cargo build --release --features video`
```

That is the *only* thing the `video` feature changes; PNG frame rendering
always works.

---

## 2. The CLI, exhaustively

```
motionrust check   PROJECT [--strict|--permissive] [--var k=v ...]
motionrust info    PROJECT [--var k=v ...]
motionrust assets  PROJECT
motionrust frame   PROJECT [--composition ID | --timeline ID] [--time 1.5s] [--output out.png]
motionrust render  PROJECT [--composition ID | --timeline ID] [--output DIR] [--mp4]
                   [--codec h264|av1] [--quality 0..10] [--speed 0..10] [--var k=v ...]
                   [--batch rows.json [--output "out/{name}.mp4"]]
motionrust snapshot PROJECT [--at "0,1.5s,3s" | --range START,END --samples N]
                   [--output DIR] [--format png|jpg] [--json]
motionrust keyframes PROJECT [--json] [--render] [--output DIR]
motionrust lint    PROJECT [--json] [--strict]
motionrust preview PROJECT [--host 127.0.0.1] [--port 4173]
motionrust docs    [TOPIC]       # schema guide expressions variables camera lint preview blocks
motionrust doctor  [PROJECT] [--json]
motionrust catalog [--query Q] [--tag T] [--json]
motionrust add     BLOCK [--output FILE]
```

| Command | What it does | Agent use |
| :-- | :-- | :-- |
| `check` | parse + validate + compile; prints `OK: <name> (N compositions, M timelines, K assets)` or diagnostics | **After every edit.** Cheapest signal. |
| `info` | canvas, fps, duration, assets, per-composition and per-timeline summaries | confirm what you wrote |
| `assets` | id, kind, preload, src, resolved path, `(MISSING)` marker | debug path problems |
| `frame` | render one PNG at `--time` | **iterate visually** |
| `render` | full PNG sequence (`frame_000000.png`, …) into `--output` (default `<project>/output/`), `--mp4` streams frames into `final.mp4` | final export |
| `snapshot` | renders frames at `--at` times, a `--range` sample set, or 5 default times; default output `<project>/.motionrust/snapshots` | **review several times in one process**; `--json` lists paths |
| `keyframes` | lists keyframe times per comp/object/property (absolute first cycle); `--render` snapshots unique times | find the moments that change |
| `lint` | audits missing assets, static scenes, overflow, title-safe, contrast, clip overlaps; `--json`, `--strict` | static QA before rendering |
| `preview` | serves a live scrubber/play viewer at `http://127.0.0.1:4173/` (blocks until killed) | interactive check |
| `docs` | prints built-in docs topics (`variables`, `camera`, `expressions`, `lint`, `preview`, `blocks`, …) | offline reference |
| `doctor` | binary version, `video` feature, FFmpeg/FFprobe on PATH, optional project compile | environment check |
| `catalog` / `add` | list/write the built-in block components (`blocks/*.yaml`) | reusable title/lower-third/caption/etc. |
| `--var k=v` | overrides top-level `variables:` (repeatable on every project command) | template variants |
| `render --batch rows.json` | one render per JSON row; `--output` may be a `{key}` template | bulk variants |

`--codec` defaults to `h264`; `av1` requires a build with `--features av1`.
`--quality` (higher = better) and `--speed` (higher = faster; AV1 only) default
to `8`.

`--output` for `render` is a **directory**. For `frame` it is a **file**.

### Time strings

`0`, `1.5s`, `2s`, `500ms`, `1.5m`, `90f`, `90frames`.
A bare number means **seconds**. Fractional seconds are fine; frames are
converted with `fps`.

### Exit behaviour

`check` exits non-zero if any **error** diagnostics were produced.
Warnings alone still exit 0 and print `OK`.

---

## 3. Hello world, verified

`hello.yaml`:

```yaml
schema: motionrust/v1
validation: strict

project:
  name: "Hello"
  settings:
    width: 640
    height: 360
    fps: 30
    duration: 2s
    background: "#0b1020"

compositions:
  - id: main
    layers:
      - id: bg
        order: 0
        objects:
          - id: panel
            type: rect
            position: [40px, 40px]
            size: [560px, 280px]
            style:
              fill: "#16233f"
              stroke: "#38bdf8"
              stroke_width: 2px

      - id: text
        order: 1
        objects:
          - id: title
            type: text
            text: "HELLO"
            position: [80px, 120px]
            style:
              font: "assets/DejaVuSans-Bold.ttf"
              font_size: 72
              color: "#f8fafc"
            animations:
              - property: opacity
                from: 0
                to: 1
                start: 0s
                duration: 0.8s
                easing: ease-out
```

```bash
./target/release/motionrust check hello.yaml
./target/release/motionrust frame hello.yaml --time 1s --output /tmp/hello.png
./target/release/motionrust render hello.yaml --output /tmp/hello_out --mp4
```

What you get: `/tmp/hello_out/final.mp4` (H.264 by default).

### The universal coordinate rules (memorise these)

* Origin `(0, 0)` is the **top-left of the canvas**. **+y goes down.**
* `position: [x, y]` is the **anchor point's** location, not the box's
  top-left, unless `anchor: top-left` (which is the default).
* `size: [w, h]` is the object's own bounding box, in **local** pixels.
* `anchor` picks which point of that box `position` refers to.
  `anchor: center` + `position: [320, 180]` = box centred on the canvas.
* `rotation` rotates **around `pivot`**, which defaults to the *anchor*.
  `anchor: top-left` + `rotation: 90` swings the box out to the left of its
  position; add `pivot: center` to spin in place.
* Children are positioned **relative to the parent's top-left**, are scaled
  by the parent, and move with the parent's animation.
* `scale: 2` doubles the box *around the pivot*; it does not change `size`.
A **group's `scale` scales each child's size but not its offset from the
group**, so it is not a camera zoom — pans via group `position` are fine, and
zoom needs per-object expression animation (see
`docs/motionscript-guide.md` §15 and the skill cookbook).

---

## 4. Project structure, fields that matter

```yaml
schema: motionrust/v1          # REQUIRED
validation: strict             # strict (default) | permissive
default_composition: main      # optional; defaults to first
default_timeline: film         # optional; defaults to first

project:
  name: "..."                  # REQUIRED, non-empty
  version: "1.0.0"             # optional metadata
  description: "..."
  author: "..."
  tags: [promo]
  metadata: {k: v}
  settings:                    # REQUIRED
    width: 1920                # > 0
    height: 1080               # > 0
    fps: 30                    # > 0
    timebase: "30"             # optional: "30", "30000/1001", "29.97", "ntsc", "pal", "film"
    duration: 10s              # REQUIRED
    background: "#0a0f12"      # colour or $palette_token
    color:
      color_space: srgb        # srgb | linear_srgb | display_p3
      bit_depth: 8             # 8 | 10 | 16 (metadata; encoder is 8)
      alpha_mode: straight     # straight | premultiplied
      palette:                 # $name tokens usable anywhere a colour is
        ink: "#f8fafc"
        sky: "#38bdf8"
    defaults:                  # inherited by every object
      font: "@heading_font"
      font_size: 42
      color: "#f8fafc"
      fill: "#ffffff"
      opacity: 1.0
      anchor: top-left
      pivot: center

includes:                      # multi-file projects, see §10
  - path: "scenes/assets.yaml"

assets:   { ... }              # see §6
fonts:    [ ... ]              # see §6
components: { ... }            # see §9
characters: { rigs: [...], characters: [...] }   # see §14
physics:  { ... }              # see §15
compositions: [ ... ]          # REQUIRED, ≥1
timelines: [ ... ]             # optional
```

### Compositions

A composition is a scene you can render on its own or cut into a timeline.

```yaml
compositions:
  # inline
  - id: intro
    name: "Intro"
    duration: 3s               # overrides project duration
    width: 1920                # optional per-composition overrides
    height: 1080
    fps: 30
    background: "#000"
    effects: [ ... ]           # see §11
    timeline: { ... }          # optional EMBEDDED timeline (see §13)
    layers: [ ... ]            # objects live inside explicit layers

  # external file
  - id: outro
    file: compositions/outro.yaml
```

An external composition file has **no top-level `schema`/`project`**
required; its root fields are `composition:`, `layers:`, optionally
`assets:`, `fonts:`, `components:`, `timeline:`. Its `composition.id` **must**
equal the id declared in the project (`E015` otherwise). External
composition files are parsed as **YAML only** — even if the project is JSON.

### Layers

```yaml
layers:
  - id: background           # unique in the composition
    name: "Background"
    order: 0                 # lower renders first; ties keep declaration order
    visible: true
    opacity: 1.0
    blend_mode: normal
    locked: false
    defaults:                # layer-scoped property defaults
      color: "#ffffff"
    objects: [ ... ]
```

`blend_mode` accepts: `normal`, `multiply`, `screen`, `overlay`, `darken`,
`lighten`, `add` (aliases `plus`, `linear-dodge`), `subtract`, `difference`,
`exclusion`, `hard-light`, `soft-light`, `color-dodge`, `color-burn`.

Layer compositing is correct-by-construction: objects inside a layer draw
flat, and **layer opacity/blend are applied once to the finished layer**, so a
20%-opacity layer does not double-fade overlapping children.

---

## 5. Objects — the complete list

```yaml
objects:
  - id: unique_id            # REQUIRED, unique across the composition
    type: rect               # REQUIRED
    name: "label"
    parent: other_object_id  # same layer; or use `children:` nesting
    visible: true
    position: [x, y]
    size: [w, h]
    anchor: top-left
    pivot: center
    rotation: 0deg
    scale: 1.0               # or [sx, sy]
    opacity: 1.0
    blend_mode: normal
    clip_path: "M 0 0 ..."   # local-space clip
    modifiers: [ {type: trim_path, start: 0, end: 0.5} ]
    style: { ... }           # §7
    effects: [ ... ]         # §11, per-object
    animations: [ ... ]      # §8
    children: [ ... ]        # nesting
```

| `type` | Aliases | Geometry knobs | Notes |
| :-- | :-- | :-- | :-- |
| `rect` | `rectangle`, `shape` | `corner_radius`/`radius` | rounded if radius > 0 |
| `rounded-rect` | `rounded_rect` | `corner_radius` (default `min(w,h)/8`) | |
| `circle` | | `radius` (default `min(w,h)/2`) | inscribed in `size` |
| `ellipse` | | | fills `size` |
| `line` | | `vertices` (≥2) or default horizontal | stroke it, don't fill |
| `polygon` | | `sides` (≥3, default 6) or `vertices` | inscribed |
| `star` | | `star_points` (≥2, default 5), `inner_radius` (default outer·0.5) | |
| `path` | | `path:` SVG data, or `vertices` (+ `closed`) | **the workhorse** |
| `svg` | | `path:` inline data **or** `asset`/`src` → `.svg` file | flat shapes only |
| `text` | | see §7 | |
| `image` | | `asset` or `src` (+ `size`) | PNG/JPEG/WebP/GIF |
| `sprite` | | `asset`, `frame_w`, `frame_h`, `columns`, `animation` | sheet slicing |
| `group` | | — | transform container; draws nothing |
| `null` | `empty` | — | same, pure transform |
| `instance` | | `component`, `props` | see §9 |

**Hidden default you must know:** a non-group object without `size` gets
`size: [160, 100]`. A text object without `size` lays out to its measured
glyph width. An `image` without `size` draws at native pixel size. Groups and
nulls default to `[0, 0]`.

### Shape geometry rules

* All geometry is authored in **local space with origin at the box's
  top-left** and positive y down. For `circle`/`ellipse`/`polygon`/`star`
  the shape is fitted to `size`.
* `path:` is full SVG path syntax: `M L H V C S Q T A Z` absolute and
  relative. It **overrides** the parametric shape.
* `vertices: [[x, y], …]` are local pixel coordinates. With percent units they
  resolve against the **parent/composition** reference box (so prefer explicit
  px for hand-drawn art).
* `morph_path:` + `morph: 0..1` bakes a **static** morph at compile time.
  Both paths must have the same sub-path count and closed-ness (`E085`).
* `fill_rule: nonzero | evenodd` controls holes.
* `modifiers: [{type: trim_path, start, end, offset}]` trims by arc-length
  fraction. Fractions must satisfy `0 ≤ start ≤ end ≤ 1`. Applying several
  trims chains them.
* An SVG **document** (`type: svg` with `src`) supports only `path`, `rect`,
  `circle`, `ellipse`, `line`, `polygon`, `polyline`; anything else is
  reported (`E088`) and skipped. Its own fill/stroke attributes are ignored —
  the object's `style` paints it, mapped from `viewBox` into `size`.

### Parenting / groups

Children are positioned in the **parent's local space**. Animating the
parent's `x/y/scale/rotation` moves and transforms the whole subtree at every
frame. This is how you build a character out of shapes with no rig.

Parent IDs must be in the same layer (`E042`), cycles are rejected (`E043`),
and duplicate IDs anywhere in the composition are rejected (`E041`).

---

## 6. Assets and fonts

```yaml
assets:                        # map form
  plate:
    type: image                # image | font | video | audio | data | image_sequence | auto
    src: "assets/forest.jpg"   # path is relative to the project file
    preload: true
  seq:
    type: image_sequence
    src: "assets/frames/f_%04d.png"
    sequence: {start: 1, count: 120, fps: 24}
  voice:
    type: audio
    src: "assets/voice.wav"
    metadata:
      role: voiceover
      gain_db: "-2"

assets:                        # list form — identical semantics
  - {id: plate, type: image, src: "assets/forest.jpg"}
```

`src` is resolved **relative to the file that declares it** (project or
external composition). An include's `src` is rewritten to an absolute path
relative to the include's own directory when merged, so sub-folder scenes stay
portable. Referencing an asset: `asset: <id>` on `image`/`sprite`/`svg`/clips,
or `@<id>` inside `style.font`, `style.font_fallbacks`, `src`-ish fields.

### Fonts

```yaml
assets:
  heading_font: {type: font, src: "../../assets/DejaVuSans-Bold.ttf", preload: true}

fonts:
  - family: "DejaVu Sans"
    weight: 700
    style: normal        # normal | italic
    asset: heading_font  # or src: "path.ttf"
```

Resolve a face with `style.font_family` + `style.font_weight` (closest weight
wins when the exact one is absent). A known-good bundled font lives at
`assets/DejaVuSans-Bold.ttf`. **Text with no resolvable
font is silently skipped at render time** — it does not error, it just
doesn't appear, so always set a font.

---

## 7. Style, text, and paints

```yaml
style:
  fill: "#38bdf8"            # solid colour
  color: "#ffffff"           # glyph/alias colour
  gradient: { ... }          # beats fill
  pattern: { ... }           # beats fill (loses to gradient, warning E081)
  stroke: "#38bdf8"          # legacy single stroke
  stroke_width: 2px
  dash: [8px, 4px]
  dash_offset: 0px
  cap: butt                  # butt | round | square
  join: miter                # miter | round | bevel
  strokes: [ ... ]           # layered stroke passes, bottom→top
  # text-only:
  font: "@heading_font"      # or a path
  font_family: "DejaVu Sans"
  font_weight: 700
  font_fallbacks: ["..."]
  font_size: 48
  align: left                # left | center | right
  letter_spacing: 2
  line_height: 1.2
  wrap: true
  max_width: 600px
```

**Colour syntax:** `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)`,
`rgba(r,g,b,a)` (alpha `0..1`), named (`transparent`, `black`, `white`, `red`,
`green`, `blue`, `yellow`, `cyan`, `magenta`, `gray`/`grey`, `orange`,
`purple`), or a `$palette_token`.

### Gradients

```yaml
style:
  gradient:
    type: linear             # linear | radial
    from: [0px, 0px]         # linear start, local space
    to: [200px, 0px]         # linear end
    # center: [50%, 50%]     # radial centre
    # radius: 60%            # radial radius (resolves vs min(w,h))
    spread: pad              # pad | repeat | reflect
    stops:
      - {offset: 0.0, color: "#38bdf8"}
      - {offset: 1.0, color: "#7c5cff"}
```

Gradients are sampled in **local space**, so they stay attached under
translate/scale/rotate and clip.

### Patterns

```yaml
style:
  pattern:
    type: checker            # checker | stripes
    cell: 12                 # checker cell size
    # period: 16, duty: 0.5, angle: 25     # stripes
    color_a: "#f8fafc"
    color_b: "#334155"
    offset: [0px, 0px]
```

### Text specifics

* `text:` plain string, **or** `spans:` rich runs (spans win; setting both is
  warning `W089`).
* `text_reveal: {mode: characters|words|lines, start, duration}` reveals
  glyphs against composition time.
* `text_path:` lays the baseline on an SVG path, `text_path_offset` shifts it.
* `align` is relative to the object box; without `size` the box is the text
  width, so align has no visible effect.

```yaml
- id: sub
  type: text
  position: [80px, 180px]
  spans:
    - {text: "Motion"}
    - {text: "Rust", color: "$sky"}
  style: {font_size: 36, font: "@heading_font"}
```

---

## 8. Animation — what actually moves

Every animation is a **property track**. Attach as `animations:` on an object:

```yaml
animations:
  - property: x
    from: 0
    to: 200
    start: 0s
    duration: 1s
    easing: ease-out
```

Fields: `property`, `from`, `to`, `start`, `duration`, `delay`, `easing`,
`repeat` (`once` (default) / integer / `infinite`), `yoyo` (`true` bounces
back and forth), `reverse`, `composition` (`replace` default, `add`,
`multiply`), `keyframes` (instead of from/to), `expression`, `preset` +
`amount`.

### Keyframes

```yaml
animations:
  - property: y
    start: 0s
    duration: 2s
    keyframes:
      - {time: 0s, value: 0, easing: ease-out}
      - {time: 1s, value: 200, easing: linear}
      - {time: 2s, value: 120}
```

Keyframe `time`s are **absolute seconds** in the animation's timeline for
keyframed tracks and are sorted; `start`/`duration` control playback looping.

### Animatable properties (verified)

| Property string | Value type | Notes |
| :-- | :-- | :-- |
| `x`, `y`, `position.x`, `position.y` | number | world px (local for children) |
| `position` | `[x, y]` | keyframes need 2-element arrays |
| `width`, `height`, `size.width`, `size.height` | number | ✔ re-lays out arms of text/images too |
| `size` | `[w, h]` | |
| `scale`, `scale.x`, `scale.y`, `scale.z` | number | around pivot |
| `rotation`, `rotation.x`, `rotation.y`, `rotation.z`, `rotation_deg` | degrees | numeric |
| `opacity`, `alpha` | 0..1 | |
| `fill`, `color` | colour string | interpolates RGB(A) |
| `stroke` | colour | |
| `stroke_width` | number | |
| `anchor`, `anchor.x`, `anchor.y` | number / `[x, y]` | |
| `path` | SVG data string | resampled to 64 points/segment for morphs |
| `gradient` | **not authorable for objects** | engine-internal type |

Inside a composition `camera.animate:` list you can additionally animate:
`camera.zoom`, `camera.fov`, `camera.position` (`.x/.y/.z`), `camera.target`
(`.x/.y/.z`), `camera.rotation` (`.x/.y/.z`). See §14b.

Things that **look** animatable but are **not**: `clip_path`, `corner_radius`,
`dash`, `blend_mode`, per-object `effects` parameters (only whole-composition
effect parameters animate, §11), `text` content, `visible`.

### Easings (exactly what the engine knows)

`linear` (default), `ease-in`, `ease-out`, `ease-in-out`, `ease-in-cubic`,
`ease-out-cubic`, `ease-in-out-cubic`, `smoothstep`, `cubic-bezier(x1,y1,x2,y2)`,
`step(n)` / `step(n, start)`, `step-start`, `step-end`, `discrete`/`hold`/
`constant`, `hermite`, `catmull-rom`, `spring`, `damped-oscillation`/`oscillate`.

**Unknown easing names fall back to `linear` silently** — `elastic-out`
appears in examples but is not a recognised name. Do not rely on it for the
shape of the curve; simulate overshoot with keyframes instead.

### Presets

`{preset: fade-in}` expands into one or more tracks. Recognised names:
`fade-in`, `fade-out`, `slide-in-left`, `slide-in-right`, `slide-in-up`,
`slide-in-down`, `pop-in`, `pulse`, `spin`, `bounce-in`, `shake`. Supply
`amount:` to size slides/shakes/spins (defaults: 120 px slide, 1.15 pulse
peak, 360° spin, 16 shake). Unknown preset names are ignored.

### Expressions

`expression:` replaces the keyframe value with a maths expression:

```yaml
- property: y
  start: 0
  duration: 2s
  expression: "20 + 40 * sin(time * 3)"
```

Available variables: `time`, `t` (local time), `duration`, `progress`
(0..1), `fps`, `frame`, `iteration`, `value` (the keyframed value at this
time); project variables are substituted textually via `${name}` before
parsing. Functions: `sin cos tan asin acos atan atan2 abs sign floor ceil round
trunc fract sqrt hypot dist exp exp2 log log10 log2 deg rad min max pow clamp
clamp01 lerp remap step smoothstep ease_in ease_out ease_in_out mod wrap
pingpong noise noise2 fbm hash hash2 rand random`. Constants: `pi`, `tau`, `e`.
Comparison and ternary operators work (`cond ? a : b`).

Expressions are small scripts (multi-line YAML `|` works):

```yaml
expression: |
  let speed = 2.0;
  fn bump(x) = ease_out(clamp(x, 0, 1));
  let wobble = sin(time * speed) * 12;
  if (time < 0.4) { 0 } else { 200 + wobble * bump((time - 0.4) / 0.8) }
```

* `let name = value;` — block-scoped local bindings; `{ ... }` blocks evaluate
  to their last expression.
* `if cond { a } else { b }`, `if (cond) a else b`, `else if`.
* `fn name(a, b) = expr;` — user-defined functions at the top of the script;
  recursion is bounded (depth 64 + step budget) and errors fall back to the
  keyframe value, like any other expression error.
* Deterministic randomness/noise: `hash(x)` / `hash2(x, y)` / `rand(seed)` →
  `[0, 1)`; `noise(x)` / `noise2(x, y)` / `fbm(x, octaves)` → `[-1, 1]`.
  Numbers accept scientific notation (`1e-3`); `min`/`max` accept 2+ args.

With `audio_react:` on the composition (see §16) expressions also see
`audio.energy`, `audio.mouth_open`, `audio.mouth_wide`, `audio.mouth_round`
and bare aliases `energy`, `mouth_open`, …

**Common mistake:** an `expression` on a property with no keyframes still
needs `start` and `duration`; an expression that mentions an unknown
variable yields a non-finite value and the engine falls back to the
keyframes (usually a static object). Test with two frames.

---

## 9. Components and instances (reusable objects)

```yaml
components:
  badge:
    params:
      label: {type: string, required: true}
      tint: {default: "$sky"}
    defaults:
      font_size: 16
    objects:
      - id: bg
        type: rounded-rect
        size: [140px, 36px]
        corner_radius: 10px
        style:
          fill: "$panel"
          strokes:
            - {color: "{{tint}}", width: 2}
      - id: cap
        type: text
        text: "{{label}}"
        position: [12px, 8px]
        style: {font: "@heading_font", color: "#000000"}

compositions:
  - id: main
    layers:
      - id: l
        objects:
          - id: hero
            type: instance
            component: badge
            position: [40px, 40px]
            props: {label: "NEW", tint: "#f59e0b"}
```

Placeholders `{{name}}` are substituted inside: `text`, `src`, `asset`,
`style.fill`, `style.color`, `style.font`, `path`, `morph_path`,
`clip_path`, `text_path`, span text/colours/fonts, gradient stop colours,
stroke pass colours (`style.strokes[].color`), **animation `expression:`
strings, tween `from`/`to` values and keyframe values**. The legacy single
`style.stroke` is **not** substituted — `stroke: "{{tint}}"` fails `E009`.
Typed numeric fields (`size`, `position`, animation `start`/`duration`) are not
substituted. Child IDs become `<instance_id>::<child_id>`.

Timing parameters work through expressions, which is how the built-in blocks
(`motionrust catalog`, `motionrust add`) are written:

```yaml
params:
  start: {default: 0}
  seconds: {default: 2.4}
objects:
  - id: pill
    type: rounded-rect
    size: [760, 92]
    style: {fill: "rgba(8, 12, 20, 0.78)"}
    animations:
      - property: opacity
        start: 0s
        duration: 999s
        expression: "clamp((time - {{start}})/0.15, 0, 1) * clamp(({{start}} + {{seconds}} - time)/0.2, 0, 1)"
```

Missing required prop → error (`E032`). Unknown component → `E030`. Unknown
prop → `E033` in strict mode. Cycles → `E031`.

---

## 10. Multi-file projects (`includes:`)

```yaml
# video.yaml
schema: motionrust/v1
project:
  name: "Big Film"
  settings: {width: 1920, height: 1080, fps: 30, duration: 20s}
includes:
  - path: "scenes/environment.yaml"
  - path: "scenes/typography.yaml"
compositions:
  - id: main
    layers: []          # the main project may add its own scene too
```

The include files are separate documents, e.g.:

```yaml
# scenes/environment.yaml
schema: motionrust/v1
project: {name: "environment"}     # ignored on merge
assets:
  # paths in an include resolve from the MAIN project's directory
  plate: {type: image, src: "scenes/art/plate.jpg"}
compositions:
  - id: environment
    duration: 20s
    layers: []
```

An included file is **another MotionScript document** (it should declare
`schema: motionrust/v1`). Includes merge:

* `assets` (map merge, **main project wins** on key clashes, warning `E101`),
* `fonts`, `components` (same merge rules),
* `compositions`, `timelines` (appended; duplicate ids warned with `E101`).

Everything else in the include (its own `project:`, `default_*`) is ignored.

> ⚠️ **Path reality check (verified):** include `src` paths resolve against the
> **main project's** directory, not the include file's directory. If your
> includes live in a subfolder, either write the path from the project root
> (`src: "scenes/art/plate.jpg"`) or keep `assets/` next to the project. Paths
> in an include are **not** rebased to the include's folder.

Includes are recursive up to 8 passes. An include that declares a schema other
than `motionrust/v1` is rejected (`E100`).

> ⚠️ **Known limitation:** when the *main project is written in `.json`*,
> `includes:` currently fails to parse (`Error: parsing X.json: expected value
> at line 1 column 1`). YAML projects with JSON or YAML includes work. If you
> need JSON, keep everything in one file or switch to YAML.

---

## 11. Effects

Effects come in two flavours, both using the same effect catalogue.

### Composition-level stack (animatable)

Runs **once over the finished composition**, in order:

```yaml
compositions:
  - id: main
    effects:
      - type: gaussian_blur
        radius: 0
        animate:
          radius:
            - {time: 0.0, value: 0.0}
            - {time: 1.5, value: 6.0}
      - type: vignette
        amount: 0.35
        radius: 0.45
        softness: 0.4
      - type: grain
        amount: 0.025
        seed: 42
```

`animate:` maps a parameter to a strictly-increasing list of `{time, value}`
in **seconds**. Only scalar parameters are animatable, and only the ones
listed below.

### Per-object stack (not animatable)

Any object can carry `effects:`; the object is rendered in isolation, the
stack applies, then it composites back — neighbours are untouched:

```yaml
- id: face
  type: path
  path: "M 100 0 C ..."
  size: [240, 300]
  style: {fill: "#f2ddc4"}
  effects:
    - {type: rim_light, angle_degrees: -140, width: 16,
       color: [255, 246, 232, 255], intensity: 0.85}
    - {type: directional_fade, angle_degrees: 90, span: 0.42,
       color: [30, 20, 34, 150]}
```

### The catalogue (required fields — all of them are mandatory)

| `type` | Required fields | Animatable |
| :-- | :-- | :-- |
| `gaussian_blur` | `radius` | `radius` |
| `motion_blur` | `angle_degrees`, `distance`, `samples` (2..32) | others + `distance` |
| `drop_shadow` | `dx`, `dy`, `blur`, `color:[r,g,b,a]`, `opacity` | `dx dy blur opacity` |
| `inner_shadow` | same as drop_shadow | same |
| `glow` | `radius`, `color`, `intensity` | `radius intensity` |
| `hue_saturation` | `hue_degrees`, `saturation`, `brightness` | all three |
| `exposure` | `stops` | `stops` |
| `contrast` | `amount`, `pivot` (0..1) | both |
| `vignette` | `amount`, `radius`, `softness` (>0) | all |
| `grain` | `amount`, **`seed`** | `amount` |
| `pixelate` | `block_size` (≥1) | `block_size` |
| `wave_distortion` | `amplitude`, `wavelength` (|λ| ≥ 0.001), `phase`, **`horizontal`** | first three |
| `chromatic_aberration` | `amount`, `angle_degrees` | both |
| `displacement_map` | `amount`, `seed` | `amount` |
| `rim_light` | `angle_degrees`, `width`, `color`, `intensity` (0..1) | all four |
| `soft_shadow` | `dx`, `dy`, `blur`, `color`, `opacity` (0..1) | `dx dy blur opacity` |
| `directional_fade` | `angle_degrees`, `span` (>0), `color` | angle, span |

Colours here are **4-element arrays** `[r, g, b, a]`, not hex strings.
`seed` fields always mean "same picture every render" — set them.

**Minimal valid snippets** (copy-paste):

```yaml
- {type: grain, amount: 0.02, seed: 1}
- {type: vignette, amount: 0.3, radius: 0.5, softness: 0.4}
- {type: glow, radius: 4, color: [255, 255, 255, 128], intensity: 1.0}
- {type: drop_shadow, dx: 4, dy: 6, blur: 8, color: [0, 0, 0, 160], opacity: 0.6}
```

---

## 12. Timeline engine

Use timelines when you have **multiple scenes** or need clip-level control.

```yaml
timelines:
  - id: film
    name: "The film"
    timebase: "30"             # or fps: 30
    duration: 14s              # defaults to last clip end
    range: {start: 0s, end: 14s}
    work_area: {start: 0s, end: 14s}   # render only this range
    loop_mode: none            # none | loop | ping_pong | hold
    reverse: false
    background: "#000000"      # overrides composition backgrounds
    markers:
      - {id: beat, time: 2s, name: "Beat 1"}
    events:
      - {id: cue, name: "show_title", time: 1.5s, payload: {section: intro}}
    tracks:
      - id: picture
        order: 0
        opacity: 1.0
        blend_mode: normal
        visible: true
        muted: false
        clips:
          - id: s1
            composition: intro
            start: 0s
            duration: 3.5s
          - id: s2
            composition: main
            start: 3.5s
            end: 7s             # alternative to duration
```

### Clip sources (exactly one)

| Field | Plays |
| :-- | :-- |
| `composition: id` | a whole composition |
| `composition: id` + `layer: id` | just one layer of it |
| `timeline: id` | a nested timeline |
| `asset: id` | an image/video/audio asset full-frame |
| `color: "#ff0000"` | a solid full-frame fill |

### Clip timing

`start`, `duration` *or* `end`, `offset` (source in-point; alias `in_point`,
with `out_point` as the source end), `trim_start`, `trim_end`, `speed`
(alias `time_scale`; negative = reverse-ish, 0 is rejected), `reverse: true`,
`loop_mode` (+ `loop_count`), `freeze_frame`, `freeze_ranges` (`{at,
duration, source_time}`), `time_remap` (`{at, source_time, easing}`).

`time_remap` easings: `linear`, `ease-in`, `ease-out`, `ease-in-out`,
`smoothstep`, `hold`.

```yaml
clips:
  - id: intro
    composition: intro
    start: 0s
    duration: 2s
    offset: 0s
    speed: 1.0
    loop_mode: loop
    freeze_ranges: [{at: 1s, duration: 0.25s, source_time: 0.5s}]
  - id: fast
    composition: intro
    start: 2s
    duration: 1s
    speed: 2.0
  - id: rewind
    composition: intro
    start: 3s
    duration: 1s
    speed: 1.0
    reverse: true
```

**Overlap sematics:** overlapping clips on the same track are *all* active
and composited in deterministic order; overlaps become automatic crossfades
for media clips.

### Rendering timelines

```bash
./target/release/motionrust frame  video.yaml --timeline film --time 4.2s --output f.png
./target/release/motionrust render video.yaml --timeline film --output out/ --mp4
```

If the project declares `default_timeline`, plain `render video.yaml`
uses it. `--composition` and `--timeline` conflict; pick one.

`render --timeline` respects `work_area` (only those frames are encoded).
Composition-only `render` renders the whole composition duration.

---

## 13. Embedded composition timelines

A composition can own a timeline that plays **inside the composition's own
clock** — useful for scenes that loop or nest:

```yaml
compositions:
  - id: scene
    duration: 4s
    layers: [ ... ]
    timeline:
      id: scene_tl
      duration: 4s
      tracks:
        - id: motion
          clips:
            - {id: inner, composition: other_scene, start: 0s, duration: 2s}
```

Rendering the composition (`--composition scene`) evaluates the embedded
timeline as well.

---

## 14. Characters and rigs (advanced)

```yaml
characters:
  rigs:
    - id: hero
      debug_bones: false
      bones:
        - {id: root, position: {x: 360, y: 300}}
        - {id: upper, parent: root, length: 60, position: {x: 0, y: -40}}
        - {id: fore, parent: upper, length: 50}
      ik:
        - {id: reach, root: upper, mid: fore, end: fore, target: {x: 120, y: 80}}
      clips:
        - id: idle
          duration: 2.0
          looped: true
          tracks:
            - bone: upper
              keyframes:
                - {time: 0, rotation: 0}
                - {time: 1, rotation: 12}
      states:
        - id: idle
          clip: idle
          transitions:
            - {to: wave, at: 2.0, duration: 0.2}
      meshes:
        - id: torso
          color: [232, 196, 160, 255]
          layer: 10
          vertices:
            - {position: {x: -30, y: 0}, weights: [{bone: root, weight: 1}]}
            - {position: {x: 30, y: 0}, weights: [{bone: root, weight: 1}]}
            - {position: {x: 30, y: 90}, weights: [{bone: root, weight: 1}]}
            - {position: {x: -30, y: 90}, weights: [{bone: root, weight: 1}]}
          triangles: [[0, 1, 2], [0, 2, 3]]
          deform:
            - {channel: mouth_open, offsets: [[2, 0, 24], [3, 0, 24]]}
      expressions:
        smile: {mouth_open: 0.2}
      visemes:
        A: {mouth_open: 1.0}
  characters:
    - id: speaker
      rig: hero
      position: {x: 360, y: 300}
      state: idle
      lip_sync: {src: "voice.wav", fps: 30, gain: 1.0}
```

* `bone.position` is local to the parent's tip; `rotation` is degrees.
* Mesh vertices are in **rig local space** (origin at the rig instance), and
  `deform` offsets are `[vertex_index, dx, dy]` scaled by the channel value.
* `state` picks a state; `transitions[].at` is seconds since entering the
  current state.
* `lip_sync` analyses the audio and drives `mouth_open/mouth_wide/
  mouth_round/energy`. Needs FFmpeg (`ffmpeg`/`ffprobe`) on PATH.
* Characters declared at project level are attached to **every** composition
  and timeline at render time.

> Rig authoring is the least forgiving part of the language. Start from
> `examples/talking-head/talking_head.yaml` and change values one at a time.

---

## 14b. Composition camera (2D pan / zoom / roll + perspective 3D)

MotionScript has a real **composition camera** (`compositions[].camera`). It
applies a post-scene view transform to the rendered composition and to
composition clips inside timelines, so every object moves together without
editing the scene.

```yaml
compositions:
  - id: main
    camera:
      zoom: 1.0                 # > 1 magnifies; default 1
      target: [480, 270]        # canvas point kept fixed; default canvas centre (alias: center)
      position: [0, 0]          # pan offset in px: camera right → scene shifts left
      rotation: 0               # roll in degrees around target
      fov: 45                   # used by the perspective 3D camera; unused in 2D
      animate:
        - {property: camera.zoom, from: 1.0, to: 1.15, start: 0s, duration: 4s, easing: ease-in-out}
        - {property: camera.position.x, from: 0, to: 24, start: 0s, duration: 4s, easing: ease-in-out}
        - {property: camera.rotation.z, from: -1.5, to: 1.5, start: 0s, duration: 4s, yoyo: true, repeat: infinite}
    layers:
      - id: content
        objects:
          - {id: dot, type: circle, position: [480, 270], size: [160, 160], style: {fill: "#38bdf8"}}
```

* `animate:` uses the normal animation entry format (`from/to`, `keyframes`,
  `expression`, `start`/`delay`/`duration`, `easing`, `repeat`, `yoyo`,
  `reverse`, `composition`). Animatable camera properties: `camera.zoom`,
  `camera.fov`, `camera.position` (`.x/.y/.z`), `camera.target` (`.x/.y/.z`),
  `camera.rotation` (`.x/.y/.z`). A non-camera property or `zoom <= 0` is
  `E111`.
* Identity camera (zoom 1, no pan/roll) is a no-op (no resampling). Samples
  outside the source when zooming out/panning fill with the composition
  background (transparent inside timeline clip targets).
* In a timeline, each composition clip evaluates the source composition's
  camera at the clip's source time and applies it before the composition effect
  stack.
* Camera is composition-level only (not inside component instances).

Manual alternatives still work when a lens transform is not what you want:

| Want | Do |
| :-- | :-- |
| pan the world without camera | animate a `group`'s `x`/`y`; children move rigidly |
| per-object push-in | animate each object's `position` + `scale` with expressions |
| orbit a few elements only | animate their `x`/`y` with `sin`/`cos` expressions |

A group's `scale` still scales child sizes but not offsets; it is not a camera
zoom.

For native 3D scenes set `camera.projection: perspective` and use 3D `mesh` /
`light` objects — see §14c.

---

## 14c. Native 3D scenes (Phase 1)

Add `projection: perspective` to the composition camera to opt into the CPU 3D
pass. Meshes are `type: mesh` objects (procedural `sphere`, `box`, `plane`,
`torus`, `ring`, `cylinder`, `cone`, `disc`, or inline `vertices`/`faces`),
lights are `type: light` objects (`point`, `directional`, `ambient`), and
transforms accept three components (`position: [x,y,z]`, `scale: [sx,sy,sz]`,
`rotation: [rx,ry,rz]`) with `position.z`, `rotation.x/y/z`, `scale.z`
animatable through tweens, keyframes or `expression:`.

```yaml
compositions:
  - id: space
    camera:
      projection: perspective
      fov: 42
      position: [0, 220, 520]
      target: [0, 0, 0]
      sky: space
      bloom: 0.9
      exposure: 1.05
    layers:
      - id: scene
        objects:
          - {id: sun_light, type: light, position: [0, 0, 0],
             light: {kind: point, color: "#fff0d2", intensity: 2.5}}
          - id: sun
            type: mesh
            mesh:
              primitive: sphere
              radius: 24
              material: {pattern: sun, emissive_strength: 1.6}
```

In a composition the 3D pass renders behind 2D overlay objects (titles,
captions, effects). See `docs/3d.md` / `motionrust docs 3d` for the full
material, light, camera and sky reference, and
`examples/3d-solar-system/video.yaml` for a complete procedural solar system.

---

## 14c. Project variables & batch rendering

```yaml
schema: motionrust/v1
variables:
  headline: "Roadmap 2027"
  accent: "#f59e0b"
  budget: 42
project:
  name: "Deck"
  settings: {width: 960, height: 540, fps: 30, duration: 5s, background: "#0b1020"}
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: title
            type: text
            text: "${headline}"
            position: [64, 56]
            size: [820, 64]
            style: {font_size: 50, color: "${accent}"}
          - id: bar
            type: rect
            position: [64, 160]
            size: [240, 12]
            style: {fill: "${accent}"}
            animations:
              - property: scale.x
                start: 0s
                duration: 999s
                expression: "ease_out(clamp(time/0.8, 0, 1)) * ${budget}/100"
```

* `${name}` is substituted in every string scalar after `includes:` are merged
  and before YAML parsing — text, colours, paths, expressions, tween
  `from:`/`to:` values. `$${name}` escapes to literal `${name}`. Unknown names
  are compile errors (`E110`).
* Declare variables as a mapping (`name: scalar`) or list
  (`variables: [{id: headline, default: "Hi", type: string}]`).
* Override on the CLI: `--var headline="Launch day" --var accent="#38bdf8"`
  (works on `check`, `info`, `frame`, `render`, `snapshot`, `lint`, `preview`).
  `info` prints resolved variables.
* Batch render rows: `motionrust render video.yaml --batch rows.json --mp4
  --output "renders/{name}.mp4"`. `rows.json` is an array of objects (or
  `{"rows":[...]}`); each row's keys become variables, `name`/`id` (or the
  1-based index) names the output, and row values win over `--var`. Output may
  be a `{key}` template or a directory; default is `<project>/output/batch/`.

See `motionrust docs variables` for a working variables + rows walkthrough.

---

## 14d. Blocks & QA tooling

* **Built-in blocks**: `motionrust catalog [--query Q] [--tag T] [--json]` lists
  9 ready-made components (`title-card`, `lower-third`, `stat-card`,
  `caption-pill`, `progress-bar`, `quote-card`, `cta-pill`, `chapter-card`,
  `glow-orb`); `motionrust add <block> [--output FILE]` writes
  `blocks/<id>.yaml` for `includes:`. Instantiate with `type: instance`,
  `component: <component>`, `props: {...}`. **Text blocks render only if the
  project has a default font** (`project.settings.defaults.font: "@font"` +
  font asset) or per-object `style.font`.
* **`lint`**: audits missing assets (`missing_asset`), unknown clip
  compositions, static scenes ≥ 3s (`sweep_static`), empty scenes, off-screen
  objects, text box overflow, text outside the 80% title-safe box, WCAG
  contrast for text-only scenes, clip overlap/zero-length. `--strict` fails on
  warnings; `--json` emits `{findings, errors, warnings, info}`.
* **`snapshot`**: `--at "0,1.5s,3s"` or `--range START,END --samples N` (default
  5 samples across the duration). Writes PNG/JPEG to `--output` (default
  `<project>/.motionrust/snapshots`).
* **`keyframes`**: lists keyframe times per comp/object/property (absolute
  first-cycle times); `--render` snapshots unique times into
  `.motionrust/keyframes`.
* **`preview`**: live viewer (`http://127.0.0.1:4173/`) with scrubber,
  play/pause (Space), frame step (←/→) and view selector; `/meta` and
  `/frame?t=1.5&composition=main&format=jpg|png&scale=0.75`. Compiled once at
  start and blocks; restart after edits. Frames come from the same deterministic
  CPU renderer.
* **`docs [topic]`** prints built-in topics; **`doctor`** checks version, video
  feature, FFmpeg/FFprobe and optional project compilation.
* **Build profile**: debug binaries are 50–100× slower on blur/grain/large
  frames — use release for `snapshot`/`preview`/`render` when effects
  are involved.

---

## 15. Physics and procedural motion (advanced)

```yaml
physics:
  fixed_dt: 0.016666667       # must be in (0, 0.1]
  substeps: 1                 # 1..32
  gravity: {x: 0, y: 420}
  wind: {x: 7, y: 0}
  turbulence: 8
  seed: 1234
  checkpoint_interval: 24
  noise_fields:
    - {id: gust, scale: 0.02, strength: 5, speed: 0.25, seed: 91}
  bodies:
    - id: floor
      body_type: fixed        # dynamic | fixed | kinematic
      shape: {box: {half_width: 320, half_height: 10}}
      position: {x: 320, y: 340}
      color: [70, 70, 80, 255]
    - id: ball
      body_type: dynamic
      shape: {circle: {radius: 16}}
      position: {x: 100, y: 60}
      mass: 1
      restitution: 0.7
      friction: 0.6
  joints:
    - {a: anchor, b: arm, kind: revolute}   # revolute | prismatic | fixed
  springs:
    - {a: body_a, b: body_b, stiffness: 30, damping: 2}
  emitters:
    - id: sparks
      origin: {x: 200, y: 120}
      rate: 12                 # particles/second
      burst: 30
      lifetime: 2
      speed: 80
      spread_degrees: 120
      angle_degrees: 0
      size: 2
      color: [255, 160, 60, 255]
      gravity: {x: 0, y: 40}
      collision_y: 330
      restitution: 0.3
  flocks:
    - id: birds
      count: 16
      bounds: [0, 0, 640, 360]
      speed: 30
      neighbor_radius: 60
      separation: 1.0
      alignment: 1.0
      cohesion: 1.0
      seed: 7
  ropes:
    - {id: rope, points: [{x: 10, y: 10}, {x: 20, y: 20}, {x: 30, y: 30}], stiffness: 0.96}
  cloths:
    - {id: flag, origin: {x: 100, y: 20}, columns: 8, rows: 6, spacing: 12,
       pinned: [[0, 0], [0, 6]]}
  paths:
    - id: guide
      closed: false
      points:
        - {time: 0, position: {x: 10, y: 10}}
        - {time: 1, position: {x: 100, y: 50}}
```

Physics is a **single project-level scene** attached to every composition,
driven by composition time (`time = 0` is the start of the simulation).
Bodies are drawn with their `color`. `shape:` must contain exactly one of
`box` or `circle`. Rapier 2D does the rigid-body work; the rest is
deterministic fixed-step.

---

## 16. Audio and video media

```yaml
assets:
  footage:
    type: video
    src: "assets/clip.mp4"
    metadata:
      fit: contain            # contain | cover | fill | none
      x: "0"
      y: "0"
      width: "100%"
      height: "100%"
      opacity: "1"
      video_fade_in: "0.25"
      video_fade_out: "0.25"
      brightness: "0"
      contrast: "0"
      saturation: "1"
      hue_degrees: "0"
      audio: "false"          # "true" to mix its embedded audio
  narration:
    type: audio
    src: "assets/voice.mp3"
    metadata:
      role: voiceover         # voiceover | voice | music | sfx | other
      volume: "0.9"
      gain_db: "0"
      pan: "-1..1"
      fade_in: "0.2"
      fade_out: "0.3"
      pitch_semitones: "0"
      lowpass_hz: "18000"
      highpass_hz: "30"
      eq_low_gain_db: "0"
      eq_mid_gain_db: "0"
      eq_high_gain_db: "0"
      compressor: "true"
      limiter: "true"
      reverb: "false"
      echo_delay_ms: "0"
      echo_decay: "0"
      noise_reduction: "false"
      normalize: "false"
```

Place them as timeline clips:

```yaml
timelines:
  - id: master
    duration: 8s
    tracks:
      - id: picture
        order: 0
        clips:
          - {id: vid, asset: footage, start: 0s, duration: 8s}
      - id: voice
        order: 10
        clips:
          - {id: vo, asset: narration, start: 0.2s, duration: 7.5s}
```

`render --mp4` with a selected timeline that has audio:

1. writes PNG-free `final.mp4` (H.264 by default, in-process),
2. renders the audio mix to `audio_mix.wav` (FFmpeg filter graph),
3. muxes it into **`final_with_audio.mp4`**.

So a timeline with audio produces **`final_with_audio.mp4`** — use that file.
`ffmpeg` and `ffprobe` must be on PATH for *any* media decode/mix; the
pure-Rust encoder only covers the video half. `volume_keyframes` takes a
JSON-in-string array: `'[{"time":0,"value":0},{"time":0.2,"value":1}]'`.
Voiceover tracks automatically sidechain-duck `music`-role tracks.

---

## 17. Validation modes and diagnostics

* `strict` (default): unknown properties, unknown types, missing files,
  out-of-range values are **errors**.
* `permissive`: most of those downgrade to **warnings**; structural problems
  (duplicate ids, cycles, missing compositions, bad canvas/fps) stay errors.
  Override per run with `--permissive` / `--strict`.

Diagnostic format:

```
error[E002]: unknown property 'bogus' (at video.yaml -> composition[main] -> layer[l] -> object[r] -> bogus)
  hint: ...
```

The location chain is the fastest debugger you have: file → composition →
layer → object → property.

Full code table is in [`docs/schema.md` §12](schema.md#12-validation-modes--diagnostic-codes).
Codes you will actually hit while authoring:

| Code | Usual cause |
| :-- | :-- |
| `E002` | typo / unsupported key (e.g. `font:` directly on an object) |
| `E009` | bad colour string or unknown `$token` |
| `E020` | asset `src` path wrong |
| `E023` | object references an unknown asset id |
| `E050` | unknown object `type` |
| `E053` | `type: text` with no `text`/`spans` |
| `E080` | malformed SVG path data |
| `E081` | gradient with <2 stops or bad spread |
| `E082` | `font_family` not in the `fonts:` registry |
| `E083` | `path` object with no `path`/`vertices`; sprite missing frame size |
| `E086` | bad text/pattern/stroke option |
| `E090` | effect missing a required field |
| `E100` | include declares an unsupported schema |
| `E101` | include redefines an asset/component/composition id |

---

## 18. The iteration loop an agent should follow

```
1. write/replace video.yaml
2. motionrust check  video.yaml          # fix every error
3. motionrust lint   video.yaml          # audit assets/layout/contrast/static
4. motionrust snapshot video.yaml --at "0.3s,<middle>,<end>" --output /tmp/snaps --json
5. look at the frames (or measure them)  # iterate 2–4
6. motionrust keyframes video.yaml --render     # optional: inspect motion times
7. motionrust preview video.yaml --port 4173    # optional live scrubber (blocks)
8. motionrust render video.yaml --output out/ [--mp4]
```

Rules that save the most time:

* **Check after every edit**, not every ten edits.
* **Render a middle frame first.** `t=0` is usually empty or mid-entrance.
* **Render 3 frames** for anything animated: early, middle, late.
* Keep the canvas small while designing (480×320 renders ~20× faster than
  1080p); switch resolution at the end. **Even dimensions are required for
  `--mp4`** (4:2:0), and `--mp4` also requires the `video` feature.
* If everything is invisible: font not set on text, or object outside the
  canvas, or a layer `opacity: 0`, or `visible: false`, or the animation is
  already finished at your timestamp.
* If a clip shows nothing: check the clip `start`/`duration` covers the time
  and the nested composition is non-empty.

### Measuring a frame without eyes

When you cannot look at an image, measure it:

```bash
python3 - <<'PY'
from PIL import Image
import numpy as np
im = np.asarray(Image.open('/tmp/a.png').convert('RGB')).astype(int)
mask = im.sum(2) > 60                       # non-background pixels
ys, xs = np.where(mask)
print('bbox y', ys.min(), ys.max(), 'x', xs.min(), xs.max(), 'px', mask.sum())
print('colour at centre', im[im.shape[0]//2, im.shape[1]//2])
PY
```

A blank PNG (`mask.sum() == 0`) means nothing drew: check font, `visible`,
layer opacity, position off-canvas. Also render a small ASCII luminance map
(resize to ~72×32, threshold into `' .:-=+*#%@'`) to see shapes.

---

## 19. Rendering cost & performance

* Software raster, 2×2 supersampled, single-threaded per frame.
* Small (480×320, 24 fps, 10 s) is seconds. 1080p30 multi-minute content is
  **minutes to hours** — plan for it.
* Heavy costs: big `gaussian_blur` radii, per-object effect stacks on many
  objects, thousands of `path` objects, large images scaled down each frame,
  and physics with many particles.
* Cheaper alternatives: use `gradient` for glows instead of blur where it
  reads fine; reuse one image asset; reduce canvas size; lower fps.
* Frames are independent, so `render` can be parallelised externally by
  splitting `--time` windows — but the built-in `render` is sequential.
* **Debug vs release matters hugely for effects.** A debug build can be
  50–100× slower than release on `gaussian_blur`, `grain`,
  `chromatic_aberration` and large canvases; always use the release binary for
  snapshot/preview/render runs of effect-heavy projects.

---

## 20. Working recipe: a 10-second scene from nothing

```yaml
schema: motionrust/v1
validation: strict

project:
  name: "Dawn Demo"
  settings:
    width: 480
    height: 320
    fps: 24
    duration: 10s
    background: "#0a0f12"
    color:
      palette:
        sky: "#2b4a63"
        sun: "#ffd9a0"
        ink: "#e9edf2"

assets:
  display_font: {type: font, src: "assets/DejaVuSans-Bold.ttf", preload: true}

fonts:
  - {family: "DejaVu Sans", weight: 700, asset: display_font}

compositions:
  - id: main
    effects:
      - {type: vignette, amount: 0.35, radius: 0.55, softness: 0.5}
      - {type: grain, amount: 0.02, seed: 11}
    layers:
      # 1. background plate with a slow push-in
      - id: bg
        order: 0
        objects:
          - id: backdrop
            type: rect
            position: [0, 0]
            size: [480, 320]
            style:
              gradient:
                type: linear
                from: [0, 0]
                to: [0, 320]
                stops:
                  - {offset: 0.0, color: "$sky"}
                  - {offset: 0.55, color: "#7b6a52"}
                  - {offset: 1.0, color: "#20261f"}
            animations:
              - {property: scale, from: 1.0, to: 1.08, start: 0, duration: 10s, easing: linear}
      # 2. light haze (blend mode screen)
      - id: haze
        order: 1
        objects:
          - id: glow
            type: ellipse
            anchor: center
            position: [240, 80]
            size: [360, 220]
            blend_mode: screen
            opacity: 0.5
            style:
              gradient:
                type: radial
                center: [50%, 50%]
                radius: 60%
                stops:
                  - {offset: 0.0, color: "#ffe9c8"}
                  - {offset: 1.0, color: "#ffe9c800"}
            animations:
              - {property: opacity, from: 0.25, to: 0.55, start: 0, duration: 5s, yoyo: true}
      # 3. title
      - id: type
        order: 2
        objects:
          - id: title
            type: text
            text: "DAWN"
            position: [40, 200]
            style: {font: "@display_font", font_size: 64, color: "$ink", letter_spacing: 6}
            text_reveal: {mode: characters, start: 0.6s, duration: 1.6s}
            animations:
              - {property: y, from: 220, to: 200, start: 0.4s, duration: 1.4s, easing: ease-out}
```

```bash
./target/release/motionrust check examples/dawn/video.yaml
./target/release/motionrust frame examples/dawn/video.yaml --time 2.5s --output /tmp/dawn.png
./target/release/motionrust render examples/dawn/video.yaml --output /tmp/dawn/ --mp4
```

---

## 21. JSON projects

Every project can be JSON: same keys, same types. File extension selects the
parser. Use `.json` when embedding in tooling.

```json
{
  "schema": "motionrust/v1",
  "validation": "strict",
  "project": {
    "name": "JSON Demo",
    "settings": {"width": 640, "height": 360, "fps": 30, "duration": "3s", "background": "#0b1020"}
  },
  "assets": {
    "display_font": {"type": "font", "src": "assets/DejaVuSans-Bold.ttf"}
  },
  "fonts": [{"family": "DejaVu Sans", "weight": 700, "asset": "display_font"}],
  "compositions": [
    {
      "id": "main",
      "duration": "3s",
      "layers": [
        {
          "id": "l",
          "objects": [
            {"id": "title", "type": "text", "text": "HELLO", "position": [40, 80],
             "style": {"font": "@display_font", "font_size": 72, "color": "#ffffff"},
             "animations": [{"property": "opacity", "from": 0, "to": 1,
                             "start": "0s", "duration": "1s", "easing": "ease-out"}]}
          ]
        }
      ]
    }
  ],
  "default_composition": "main"
}
```

JSON specifics:

* Time values must be strings (`"3s"`) or numbers (seconds).
* Lengths are strings (`"40px"`, `"50%"`) or numbers (px).
* Colours are strings.
* `null`/absence behave like omissions in YAML.
* External composition **files** are YAML only; inline JSON compositions are
  fine.
* `includes:` in a JSON project is currently broken (see §10) — inline.

---

## 22. Units and defaults cheat sheet

| Kind | Accepts | Default / resolve basis |
| :-- | :-- | :-- |
| Length | `100`, `100px`, `50%`, `0.5norm`, `norm(0.5)` | number = px; `%`/`norm` resolve vs parent size (or composition) |
| Angle | `45`, `45deg`, `1.57rad`, `0.25turn` | number = degrees |
| Time | `5`, `5s`, `500ms`, `1.5m`, `90f` | number = seconds; `f` uses fps |
| Opacity | `0.5`, `50%` | clamped 0..1 |
| Position | `[x, y]` or `{x, y}` | |
| Size | `[w, h]`, `{width, height}`, `{w, h}` | |
| Scale | `1.5`, `"150%"`, `[sx, sy]`, `{x, y}` | 1.0 |
| Anchor/Pivot | `[x, y]`, `{x, y}`, `top-left`, `top-center`, `top-right`, `center-left`, `center`/`middle`, `center-right`, `bottom-left`, `bottom-center`, `bottom-right`, `top`, `left`, `right`, `bottom` | top-left for anchor, center for pivot |
| Colour | `#rgb/#rgba/#rrggbb/#rrggbbaa`, `rgb()`, `rgba()`, names, `$token` | |

---

## 23. Copy-paste gotchas (the list I wish I had)

1. **`font:` goes inside `style`**, never directly on a text object (`E002`).
2. A **text object with no font renders nothing** and logs a warning to
   stderr. Always set `style.font` or `font_family`.
3. `size` is optional for text/images, but **not** for shapes you want to see
   (default `160×100`).
4. **All effect parameters are mandatory**; missing fields are `E090`.
   Effect colours are `[r,g,b,a]` arrays.
5. **`--mp4` needs the default `video` feature** (included unless built with `--no-default-features`) and even dimensions.
6. A timeline with audio renders **`final_with_audio.mp4`**, not `final.mp4`.
7. Unknown **easing names** are silently linear; unknown **properties** are
   errors. Trust `check` for properties, test visually for easings.
8. `includes:` + a JSON main project currently fails to parse; use YAML.
9. `--composition` and `--timeline` are mutually exclusive.
10. Timeline `work_area` controls which frames `render` emits.
11. Object order within a layer is the declaration order; layers are sorted by
    `order`. Overlapping shapes are drawn first-declared-first.
12. Gradients/patterns are sampled **in local space**; if a gradient moves
    with the object that's correct, if it should be screen-fixed, animate its
    `from`/`to` or use the composition-level look instead.
13. Physics/characters are rendered **after** all layers on every composition,
    regardless of layer order.
14. Render the middle of the animation, not `t=0`.

---

## 24. Where the examples are

| Example | Teaches |
| :-- | :-- |
| `graphics-typography/` | shapes, gradients, patterns, SVG, paths, text reveals, text-on-path |
| `character-physics/` | rigs + Rapier physics in one project |
| `talking-head/` | skinned face, lip sync from real audio |
| `full-schema/` (+ `docs/full-schema-example.yaml`) | **single-file, strict-valid reference covering the entire schema** (variables, includes, components, characters, physics, all object types, styles, animations, all 17 effects, camera, media metadata, all timeline clip controls) |
| `blocks/*.yaml` (repo `blocks/`) | built-in component blocks for `catalog`/`add` |

---

## 25. If you only remember five things

1. `schema: motionrust/v1` + `project.settings` (width/height/fps/duration) +
   at least one `composition` with `layers` → `objects`.
2. Top-left origin, +y down, `position` is the **anchor** point.
3. `check` after each edit, `lint` before rendering, `snapshot`/`frame` at a
   mid-animation time to see it.
4. Effects need **all** their fields; colours in effects are arrays.
5. `--mp4` = default build (H.264; `--features av1` for AV1) + even dimensions; audio goes to
   `final_with_audio.mp4`. For variants: `variables:` + `${name}` + `--var` /
   `render --batch rows.json`.
