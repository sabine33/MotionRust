# MotionScript cheatsheet (schema `motionrust/v1`)

> A complete, strict-valid project using every key in this file lives at
> `references/full-schema-example.yaml` (runnable copy:
> `examples/full-schema/video.yaml`).

Compact reference. Every field listed here has been checked against the
engine. Required keys are marked **(R)**; everything else is optional.

---

## Units

| Kind | Accepted | Bare number means | Resolves against |
| :-- | :-- | :-- | :-- |
| length | `12`, `12px`, `50%`, `0.5norm`, `0.5n`, `norm(0.5)` | px | parent size, else canvas |
| angle | `45`, `45deg`, `1.57rad`, `0.25turn` | degrees | — |
| time | `2`, `2s`, `500ms`, `1.5m`, `90f`, `90frames` | seconds | fps for `f` |
| opacity | `0.5`, `50%` | unit 0..1 | — |
| scale | `1.5`, `"150%"`, `[sx,sy]`, `{x,y}` | factor | — |
| anchor/pivot | `[x,y]`, `{x,y}`, preset name | — | object `size` |
| size | `[w,h]`, `{width,height}`, `{w,h}` | px | — |
| position | `[x,y]`, `{x,y}` | px | — |
| colour | `#rgb #rgba #rrggbb #rrggbbaa`, `rgb(r,g,b)`, `rgba(r,g,b,a)` (a 0..1), `transparent black white red green blue yellow cyan magenta gray grey orange purple`, `$token` | — | — |

Anchor presets: `top-left top-center top-right center-left center center-right
bottom-left bottom-center bottom-right` (+ `top left right bottom middle`).

---

## Root document

```yaml
schema: motionrust/v1            # (R)
validation: strict              # strict | permissive
default_composition: main
default_timeline: film

variables:                       # optional; ${name} placeholders everywhere
  headline: "Hello world"        # mapping form: scalar values
  accent: "#38bdf8"
  budget: 42
  # list form also accepted:
  # variables: [{id: headline, default: "Hello", type: string}]

project:                        # (R)
  name: "..."                   # (R, non-empty)
  version: "1.0.0"
  description: "..."
  author: "..."
  tags: [a, b]
  metadata: {key: value}
  settings:                     # (R)
    width: 1280                 # (R) > 0
    height: 720                 # (R) > 0
    fps: 30                     # (R) > 0
    timebase: "30"              # "30" | "30000/1001" | "29.97" | "ntsc" | "pal" | "film"
    duration: 6s                # (R)
    background: "#0b1020"
    color:
      color_space: srgb         # srgb | linear_srgb | display_p3
      bit_depth: 8              # 8 | 10 | 16 (metadata; encoder is 8-bit)
      alpha_mode: straight      # straight | premultiplied
      palette: {ink: "#f8fafc", sky: "#38bdf8"}
    defaults:                   # inherited by every object
      font: "@font_asset"
      font_family: "DejaVu Sans"
      font_weight: 700
      font_size: 42
      color: "#f8fafc"
      fill: "#ffffff"
      opacity: 1.0
      anchor: top-left
      pivot: center

includes:                       # multi-file, YAML main project
  - path: "scenes/assets.yaml"

assets: {}                      # see Assets
fonts: []                       # see Fonts
components: {}                  # see Components
characters: {rigs: [], characters: []}
physics: {}
compositions: []                # (R) ≥ 1
timelines: []
```

`includes:` merges only `assets`, `fonts`, `components`, `compositions`,
`timelines`. Main project wins map-key collisions. Include `src` paths
resolve against the **main project's** directory (not the include's folder),
so write them from the project root.

### Variables (`${name}`)

* Declared at top level under `variables:` (string, number, or boolean).
* `${name}` is substituted in **every string scalar** after includes merge and
  before YAML parsing — text, colours, asset paths, animation `expression:`
  strings, tween `from:`/`to:` values. `$${name}` escapes to literal `${name}`.
* Unknown placeholder → compile error `E110`.
* Override on the CLI with `--var name=value` (repeatable);
  `render PROJECT --batch rows.json` renders one variant per JSON row
  (`name`/`id` names the output; `--output` accepts `{key}` templates).
* `motionrust info` prints resolved variables.

---

## Composition

```yaml
- id: main                      # (R)
  name: "Main"
  file: compositions/main.yaml  # external alternative (then no inline body)
  width: 1280                   # per-composition override
  height: 720
  fps: 30
  timebase: "30"
  duration: 6s
  background: "#000000"
  color: {palette: {local: "#f00"}}
  defaults: {font_size: 40}
  camera:                       # optional 2D composition camera (or perspective 3D)
    projection: 2d              # 2d (default) | perspective (native 3D pass)
    zoom: 1.1                   # > 1 magnifies (default 1; 2D)
    target: [640, 360]          # canvas point kept fixed (default center; alias: center)
    position: [0, 0]            # pan offset px (2D); [x,y,z] world position in 3D
    rotation: 0                 # roll degrees around target (2D); [rx,ry,rz] in 3D
    fov: 45                     # used by the perspective 3D camera; ignored in 2D
    # 3D-only camera keys: near, far, sky (none|stars|space), sky_density,
    # sky_seed, sky_nebula, bloom, bloom_threshold, bloom_radius, exposure, ssaa
    animate:                    # same animation entries as objects
      - {property: camera.zoom, from: 1.0, to: 1.35, start: 0s, duration: 4s, easing: ease-in-out}
      - {property: camera.position.x, from: 0, to: 120, start: 0s, duration: 4s}
      - {property: camera.target.x, from: 640, to: 700, start: 0s, duration: 4s}
      - {property: camera.rotation.z, from: -2, to: 2, start: 1s, duration: 3s, yoyo: true, repeat: infinite}
  effects: []                   # see Effects
  audio_react:                  # expose audio channels to expressions
    src: "voice.wav"
    fps: 30
    gain: 1.0
    offset: 0s
    duration: 0s                # 0 = whole file
  timeline: {}                  # optional embedded timeline
  layers: []                    # see Layers (objects live inside layers)
```

External composition file shape:

```yaml
composition: {id: main, duration: 6s}   # id must match the project declaration
assets: {}
fonts: []
components: {}
layers: [ ... ]
# or objects: [ ... ]
timeline: {}
```

---

## Layers

```yaml
- id: background                # (R) unique
  name: "Background"
  order: 0                      # ascending render order; ties keep declaration order
  visible: true
  opacity: 1.0
  blend_mode: normal
  locked: false
  defaults: {color: "#fff"}
  objects: []                   # (R-ish; the scene)
```

---

## Object (all types)

```yaml
- id: unique_id                 # (R), unique in the composition
  type: rect                    # (R)
  name: "label"
  parent: other_id              # same layer; or nesting via children:
  visible: true
  position: [x, y]
  size: [w, h]
  anchor: top-left
  pivot: center
  rotation: 0deg
  scale: 1.0                    # or [sx, sy] / {x, y}
  opacity: 1.0
  blend_mode: normal
  clip_path: "M 0 0 L 100 0 L 100 100 Z"
  modifiers:
    - {type: trim_path, start: 0.0, end: 0.5, offset: 0.0}
  style: {}                     # see Style
  effects: []                   # per-object, see Effects
  animations: []                # see Animation
  defaults: {}                  # object-scoped defaults for children
  children: []                  # nesting
```

Defaults if omitted: `size` = `[160, 100]` (groups/nulls `[0,0]`, text =
measured, image = native), `anchor` = `top-left`, `pivot` = anchor,
`scale` = `1`, `rotation` = `0`, `opacity` = `1`, `visible` = `true`.

### Type-specific fields

| type | fields |
| :-- | :-- |
| `rect` (`rectangle`,`shape`) | `corner_radius` / `radius` |
| `rounded-rect` | `corner_radius` / `radius` (default `min(w,h)/8`) |
| `circle` | `radius` (default `min(w,h)/2`) |
| `ellipse` | — |
| `line` | `vertices` (≥2; default horizontal), `closed` |
| `polygon` | `sides` (≥3, default 6) **or** `vertices` |
| `star` | `star_points` (≥2, default 5), `inner_radius` (default 0.5·outer) |
| `path` | `path` SVG data **or** `vertices`; `closed`, `morph_path`, `morph` 0..1 |
| `svg` | `path` inline data **or** `asset`/`src` to an `.svg` file |
| `text` | `text` **or** `spans`; `text_reveal`, `text_path`, `text_path_offset` |
| `image` | `asset` **or** `src` |
| `sprite` | `asset`/`src`, `frame_w`, `frame_h`, `columns`, `animation` **or** `sprite_states`+`state`+`transitions` |
| `group` (`null`,`empty`) | `children` |
| `instance` | `component`, `props` |

Any shape also accepts `fill_rule: nonzero|evenodd`, `clip_path`.

SVG path syntax: `M L H V C S Q T A Z`, absolute + relative, comma/space
separated. Multiple subpaths allowed.

SVG **document** support: `path rect circle ellipse line polygon polyline`
only; anything else is reported `E088` and skipped; the object `style` paints
the whole document; the document `viewBox` maps into `size`.

---

## Style

```yaml
style:
  fill: "#38bdf8"
  color: "#ffffff"              # glyph colour for text
  gradient:
    type: linear                # linear | radial
    from: [0, 0]                # linear
    to: [200, 0]
    # center: [50%, 50%]        # radial
    # radius: 60%               # radial (vs min(w,h))
    spread: pad                 # pad | repeat | reflect
    stops:
      - {offset: 0.0, color: "#38bdf8"}
      - {offset: 1.0, color: "#7c5cff"}
  pattern:
    type: checker               # checker | stripes
    cell: 12                    # checker
    # period: 16, duty: 0.5, angle: 25    # stripes
    color_a: "#f8fafc"
    color_b: "#334155"
    offset: [0, 0]
  stroke: "#38bdf8"
  stroke_width: 3px
  dash: [8px, 4px]
  dash_offset: 0px
  cap: butt                     # butt | round | square
  join: miter                   # miter | round | bevel
  miter_limit: 4
  strokes:                      # layered passes, drawn bottom → top
    - {color: "rgba(56,189,248,0.35)", width: 9px, join: round}
    - {color: "#38bdf8", width: 2.5px, join: round}
  # text only
  font: "@font_asset"           # or a path to a .ttf/.otf
  font_family: "DejaVu Sans"
  font_weight: 700
  font_fallbacks: ["..."]
  font_size: 48
  align: left                   # left | center | right
  letter_spacing: 2
  line_height: 1.2
  wrap: true
  max_width: 600px
```

Precedence: `gradient` > `pattern` > `fill`. Setting both gradient and pattern
warns (`E081`) and gradient wins. Gradients/patterns sample in **local**
object space.

---

## Text extras

```yaml
- id: title
  type: text
  text: "PLAIN"                 # ignored if spans present (warning W089)
  spans:
    - {text: "Rich ", color: "$ink"}
    - {text: "text", color: "#38bdf8", font: "@font_asset", font_size: 40}
  text_reveal:
    mode: characters            # characters | words | lines
    start: 0.4s
    duration: 1.2s
  text_path: "M 0 14 Q 135 -10 270 14"
  text_path_offset: 3px
  style: {font: "@font_asset", font_size: 36, color: "#fff"}
```

Text with no resolvable font is **skipped at render time** — it does not error.

---

## Assets

```yaml
assets:
  id:
    type: image                 # image | font | video | audio | data | image_sequence | auto
    src: "assets/file.png"      # relative to the declaring file
    preload: true
    metadata: {key: "value"}    # all values are strings
    sequence:                   # only for image_sequence
      start: 1
      count: 120
      fps: 24
```

List form: `- {id: name, type: image, src: "...", preload: true}`.
Reference with `asset: id` on objects/clips, or `@id` in `style.font`,
`style.font_fallbacks`, etc.

Sequence filename pattern uses `%0Nd`, e.g. `frames/f_%04d.png`.

---

## Fonts

```yaml
fonts:
  - family: "DejaVu Sans"
    weight: 700                 # default 400
    style: normal               # normal | italic
    asset: font_asset           # or src: "path.ttf"
```

Resolve via `style.font_family` + `style.font_weight` (closest weight).
Unknown family = `E082`. Duplicate (family, weight, style) = `E087`.

---

## Components

```yaml
components:
  badge:
    params:
      label: {type: string, required: true}
      tint: {default: "$sky"}   # or a bare default value
    defaults: {font_size: 16}
    objects:
      - {id: bg, type: rounded-rect, size: [140, 36], style: {fill: "{{tint}}"}}
      - {id: cap, type: text, text: "{{label}}", position: [12, 8],
         style: {font: "@font_asset", color: "#000"}}

# use
- id: hero
  type: instance
  component: badge
  position: [40, 40]
  props: {label: "NEW", tint: "#f59e0b"}
```

`{{name}}` substitutes inside text, src, asset, `style.fill`, `style.color`,
`style.font`, path, morph_path, clip_path, text_path, span text/colour/font,
gradient stop colours, **stroke pass colours** (`style.strokes[].color`), and
**animation `expression:` strings, tween `from`/`to` values and keyframe
values**. It does **not** substitute the legacy single `style.stroke`:
`stroke: "{{tint}}"` fails with `E009`; use `strokes: [{color: "{{tint}}",
width: 2}]`, or numeric geometry fields (`size`/`position`). Child ids become
`<instance>::<child>`.

Parameterise timing through expressions (numbers become strings after
substitution; `ease_out`/`clamp` are built in):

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

Errors: unknown component `E030`, cycle `E031`, missing required prop `E032`,
unknown prop `E033` (strict).

### Built-in blocks (`catalog` / `add`)

`motionrust catalog [--query Q] [--tag T] [--json]` lists 9 ready-made
component blocks; `motionrust add <id> [--output FILE]` writes one (`blocks/<id>.yaml`)
for `includes:`. Blocks: `title-card`, `lower-third`, `stat-card`,
`caption-pill`, `progress-bar`, `quote-card`, `cta-pill`, `chapter-card`,
`glow-orb`. Text blocks need a project default font (`project.settings.defaults.font:
"@font"` + a font asset) or text is skipped.

---

## Animation

```yaml
animations:
  - property: x                 # see list below
    from: 0
    to: 200
    start: 0s
    duration: 1s
    delay: 0s
    easing: ease-out
    repeat: 3                   # integer | infinite | omitted = once
    yoyo: true
    reverse: false
    composition: replace        # replace | add | multiply
    expression: "..."           # overrides from/to/keyframes value
    preset: slide-in-left       # alternative to property
    amount: 120                 # preset magnitude
    keyframes:                  # alternative to from/to
      - {time: 0s, value: 0, easing: ease-out}
      - {time: 1s, value: 200, easing: linear}
```

Values can be numbers, `[x,y]`, `[x,y,z]`, colours, `$tokens`, or SVG path
strings (for `path`).

Animatable properties:
`x y position position.x position.y width height size size.width size.height
scale scale.x scale.y scale.z rotation rotation.x rotation.y rotation.z
rotation_deg opacity alpha fill color stroke stroke_width anchor anchor.x
anchor.y path`.
Inside a composition `camera.animate:` list: `camera.zoom`, `camera.fov`,
`camera.position` (`.x/.y/.z`), `camera.target` (`.x/.y/.z`),
`camera.rotation` (`.x/.y/.z`).

Easings: `linear ease-in ease-out ease-in-out ease-in-cubic ease-out-cubic
ease-in-out-cubic smoothstep cubic-bezier(x1,y1,x2,y2) step(n) step(n,start)
step-start step-end discrete hold constant hermite catmull-rom spring
damped-oscillation`.
**Unrecognised names fall back to linear.**

Presets: `fade-in fade-out slide-in-left slide-in-right slide-in-up
slide-in-down pop-in pulse spin bounce-in shake`.
Default magnitudes: slide 120 px, pulse peak 1.15, spin 360°, shake 16.

Expression variables: `time t duration progress fps frame iteration value`
(+ project variables substituted textually via `${name}`).
Audio (with `audio_react`): `audio.energy audio.mouth_open audio.mouth_wide
audio.mouth_round` + bare `energy mouth_open mouth_wide mouth_round`.

**Scripting syntax** inside `expression:` (multi-line via YAML `|`):

```
let speed = 2.0; let wobble = sin(time * speed) * 12;      # locals (scoped to blocks)
fn bump(x) = ease_out(clamp(x, 0, 1));                     # user functions (top of script)
if cond { a } else { b }   /   if (cond) a else b   /   cond ? a : b
{ let x = 1; x * 2 }                                        # block expression
```

Functions: `sin cos tan asin acos atan atan2 abs sign floor ceil round trunc
fract sqrt hypot dist exp exp2 log log10 log2 deg rad min max pow clamp
clamp01 lerp remap step smoothstep ease_in ease_out ease_in_out mod wrap
pingpong noise noise2 fbm hash hash2 rand random`.
Constants: `pi tau e`. Operators: `+ - * / % ^ ! == != < <= > >= && || ?:`
(numbers accept scientific notation `1e-3`; `min`/`max` accept 2+ args).

* `hash(x)` / `hash2(x, y)` / `rand(seed)` — deterministic PRNG in `[0, 1)`.
* `noise(x)` (1D) / `noise2(x, y)` / `fbm(x, octaves)` — value noise in `[-1, 1]`.
* User-function recursion is bounded (depth 64 + step budget); errors fall back
  to keyframes like any other expression error.

---


## Native 3D (Phase 1)

```yaml
camera: {projection: perspective, fov: 45, position: [0, 120, 420], target: [0, 0, 0],
         sky: space, bloom: 0.9, exposure: 1.05, ssaa: 1}
layers:
  - id: scene
    objects:
      - {id: sun_light, type: light, position: [0, 0, 0],
         light: {kind: point, color: "#fff0d2", intensity: 2.5, range: 0}}
      - {id: ambient, type: light, light: {kind: ambient, intensity: 0.18}}
      - id: planet
        type: mesh
        position: [0, 0, 0]         # [x, y, z]; also scale [x,y,z], rotation [rx,ry,rz]
        mesh:
          primitive: sphere         # sphere|box|plane|torus|ring|cylinder|cone|disc
          radius: 8                 # box: size [w,h,d]; ring: inner_radius/outer_radius
          segments: 48              # ring: 64-256; also rings: 24
          material:
            pattern: earth          # solid|noise|bands|earth|mars|rock|sun|rings
            color: "#0d3f8f"        # palette base colours (color2, color3, spot_color)
            atmosphere: "#4ea3ff"
            atmosphere_strength: 1.0
            roughness: 0.5
            specular: 0.4
            seed: 4
        animations:                 # position.x/y/z, rotation.x/y/z, scale.x/y/z
          - {property: position.x, expression: "90 * cos(0.5 * time)", start: 0s, duration: 10s}
          - {property: position.z, expression: "90 * sin(0.5 * time)", start: 0s, duration: 10s}
          - {property: rotation.y, expression: "24 * time", start: 0s, duration: 10s}
```

- Inline mesh: `mesh.vertices: [[x,y,z],…]`, `mesh.faces: [[i,j,k],…]`, optional
  `mesh.uvs`, `mesh.flat_shading` (default true).
- Material extras: `emissive`, `emissive_strength`, `opacity`,
  `double_sided`, `spot_lat`/`spot_lon`/`spot_radius` (oval storm on `bands`),
  `bands`, `turbulence`, `scale`, `texture_width`/`texture_height`.
- Light kinds: `point` (default, uses object 3D position; `range: 0` = no
  falloff), `directional` (`direction: [x,y,z]`), `ambient`.
- 3D errors: `E112` bad camera projection/fov/near/far/bloom/exposure;
  `E113` invalid mesh/light or missing `mesh:`/`light:` block.
- Coordinates: +Y up, right-handed, world units = pixels. The 3D pass renders
  behind 2D overlays in the same composition. See `motionrust docs 3d`.

## Effects

```yaml
effects:
  - type: gaussian_blur
    radius: 2.0
    animate:                    # scalar params only, strictly increasing times
      radius:
        - {time: 0.0, value: 0.0}
        - {time: 1.0, value: 8.0}
```

| type | required fields | animatable |
| :-- | :-- | :-- |
| `gaussian_blur` | `radius` | radius |
| `motion_blur` | `angle_degrees`, `distance`, `samples` 2..32 | angle, distance |
| `drop_shadow` | `dx`, `dy`, `blur`, `color:[r,g,b,a]`, `opacity` | dx dy blur opacity |
| `inner_shadow` | same | same |
| `glow` | `radius`, `color`, `intensity` | radius, intensity |
| `hue_saturation` | `hue_degrees`, `saturation`, `brightness` | all |
| `exposure` | `stops` | stops |
| `contrast` | `amount`, `pivot` | both |
| `vignette` | `amount`, `radius`, `softness` (>0) | all |
| `grain` | `amount`, `seed` | amount |
| `pixelate` | `block_size` ≥1 | block_size |
| `wave_distortion` | `amplitude`, `wavelength`, `phase`, `horizontal` | first three |
| `chromatic_aberration` | `amount`, `angle_degrees` | both |
| `displacement_map` | `amount`, `seed` | amount |
| `rim_light` | `angle_degrees`, `width`, `color`, `intensity` 0..1 | all |
| `soft_shadow` | `dx`, `dy`, `blur`, `color`, `opacity` 0..1 | dx dy blur opacity |
| `directional_fade` | `angle_degrees`, `span`, `color` | angle, span |

Colours are `[r,g,b,a]`. Missing fields = `E090`.

---

## Blend modes

`normal multiply screen overlay darken lighten add subtract difference
exclusion hard-light soft-light color-dodge color-burn`
(aliases: `plus`/`linear-dodge` = add).

---

## Timeline

```yaml
timelines:
  - id: film                    # (R)
    name: "Film"
    timebase: "30"              # or fps: 30
    duration: 12s               # defaults to last clip end
    range: {start: 0s, end: 12s}
    work_area: {start: 0s, end: 12s}   # what `render` emits
    loop_mode: none             # none | loop | ping_pong | hold
    reverse: false
    background: "#000000"
    markers: [{id: m1, name: "Beat", time: 2s, duration: 0.5s, color: "#f00"}]
    events: [{id: e1, name: "cue", time: 1.5s, payload: {k: v}}]
    tracks:
      - id: picture             # (R) unique in timeline
        name: "Picture"
        order: 0
        visible: true
        muted: false
        locked: false
        opacity: 1.0
        blend_mode: normal
        clips:
          - id: c1              # (R) unique in timeline
            name: "Scene 1"
            composition: intro  # one source:
            # layer: foreground #   composition + layer
            # timeline: other   #   nested timeline
            # asset: footage    #   asset clip
            # color: "#000000"  #   solid fill
            start: 0s
            duration: 3s        # or end: 3s
            offset: 0s          # source in-point (alias in_point)
            # out_point: 5s
            trim_start: 0s
            trim_end: 0s
            speed: 1.0          # alias time_scale; 0 rejected
            reverse: false
            loop_mode: none     # none | loop | ping_pong | hold
            loop_count: 2
            freeze_frame: 1.5s
            freeze_ranges:
              - {at: 2s, duration: 0.5s, source_time: 1.5s}
            time_remap:
              - {at: 0s, source_time: 0s, easing: ease-in-out}
              - {at: 2s, source_time: 3s, easing: linear}
            order: 0
            visible: true
            opacity: 1.0
            blend_mode: normal
```

`time_remap` easings: `linear ease-in ease-out ease-in-out smoothstep hold`.

---

## Characters

```yaml
characters:
  rigs:
    - id: rig_id                # (R)
      debug_bones: false
      bones:
        - {id: root, parent: null, layer: 0, length: 0, position: {x: 0, y: 0}, rotation: 0, scale: 1}
        - {id: arm, parent: root, length: 60, position: {x: 0, y: -40}}
      ik:
        - {id: reach, root: arm, mid: fore, end: hand, target: {x: 0, y: 0}, enabled: true}
      clips:
        - id: idle              # (R)
          duration: 2.0
          looped: true
          tracks:
            - bone: arm
              keyframes: [{time: 0, rotation: 0}, {time: 1, rotation: 12}]
      states:
        - id: idle
          clip: idle
          transitions: [{to: wave, at: 2.0, duration: 0.2, trigger: null}]
      meshes:
        - id: torso
          color: [232, 196, 160, 255]
          texture: "art/torso.png"     # optional, vertices need `uv`
          layer: 10
          vertices:
            - {position: {x: -20, y: 0}, weights: [{bone: arm, weight: 1}], uv: [10, 10]}
          triangles: [[0, 1, 2]]
          deform:
            - {channel: mouth_open, offsets: [[1, 0, 12], [2, 0, 12]]}
      sprite:                       # optional sprite rig
        src: "art/atlas.png"
        frame_width: 64
        frame_height: 64
        columns: 4
        animations:
          walk: {frames: [0,1,2,3], fps: 10, looped: true}
      expressions: {smile: {mouth_open: 0.2}}
      visemes: {A: {mouth_open: 1.0}}
  characters:
    - id: hero
      rig: rig_id
      position: {x: 360, y: 300}
      scale: 1.0
      state: idle
      clip: idle
      sprite_animation: walk
      expression: smile
      viseme: A
      start_time: 0
      lip_sync: {src: "voice.wav", fps: 30, duration_seconds: 0, offset_seconds: 0, gain: 1.0}
      ik_targets: {reach: {x: 100, y: 50}}
      follow: {target: {x: 0, y: 0}, stiffness: 2.0}
      look_at: {target: {x: 100, y: 100}, bone: root}
      controller: {move_speed: 80, acceleration: 300, gravity: 900, jump_speed: 260, ground_y: 0}
      input: {horizontal: 1, jump: false}
      jump_at: 1.5
```

Rigs declared at project level render on **every** composition.
`lip_sync` needs FFmpeg. Mesh vertices are rig-local; `deform` entries are
`[vertex_index, dx, dy]` multiplied by the channel value.

---

## Physics

```yaml
physics:
  fixed_dt: 0.016666667         # (0, 0.1]
  substeps: 1                   # 1..32
  gravity: {x: 0, y: 420}
  wind: {x: 0, y: 0}
  turbulence: 0
  seed: 0
  checkpoint_interval: 30
  bodies:
    - id: body                  # (R)
      body_type: dynamic        # dynamic | fixed | kinematic
      shape: {circle: {radius: 10}}     # or {box: {half_width: 20, half_height: 10}}
      position: {x: 0, y: 0}
      velocity: {x: 0, y: 0}
      mass: 1                   # > 0
      restitution: 0
      friction: 0.6
      color: [200, 200, 200, 255]
      force: {x: 0, y: 0}
      impulse: {x: 0, y: 0}
  joints:
    - {a: id1, b: id2, kind: revolute, anchor_a: {x: 0, y: 0}, anchor_b: {x: 0, y: 0}}
    # kind: fixed | revolute | prismatic
  springs:
    - {a: id1, b: id2, stiffness: 30, damping: 2, rest_length: 10}
  emitters:
    - {id: sparks, origin: {x: 0, y: 0}, rate: 12, burst: 30, lifetime: 2,
       speed: 80, spread_degrees: 90, angle_degrees: 0, size: 2,
       color: [255,160,60,255], gravity: {x: 0, y: 40}, wind: {x: 0, y: 0},
       turbulence: 0, collision_y: 330, restitution: 0.3}
  flocks:
    - {id: birds, count: 16, bounds: [0, 0, 640, 360], speed: 30,
       neighbor_radius: 60, separation: 1, alignment: 1, cohesion: 1, seed: 7}
  ropes:
    - {id: rope, points: [{x: 0, y: 0}, {x: 10, y: 10}], iterations: 8, stiffness: 0.96}
  cloths:
    - {id: flag, origin: {x: 0, y: 0}, columns: 8, rows: 6, spacing: 12,
       iterations: 8, pinned: [[0, 0], [0, 6]]}
  paths:
    - {id: guide, closed: false, points: [{time: 0, position: {x: 0, y: 0}},
                                          {time: 1, position: {x: 100, y: 50}}]}
  noise_fields:
    - {id: gust, scale: 0.025, strength: 1, speed: 0, seed: 0}
```

Project-level, one scene, driven by composition time from 0.

---

## Media asset metadata (all strings)

Video: `fit` (`contain|cover|fill|none`), `x`, `y`, `width`, `height`,
`rotation_degrees`, `opacity`, `video_fade_in`, `video_fade_out`,
`brightness`, `contrast`, `saturation`, `hue_degrees`, `audio` (`"true"`).

Audio: `role` (`voiceover|voice|music|sfx|other`), `volume`, `gain_db`, `pan`,
`fade_in`, `fade_out`, `pitch_semitones`, `lowpass_hz`, `highpass_hz`,
`eq_low_gain_db`, `eq_mid_gain_db`, `eq_high_gain_db`, `compressor`, `limiter`,
`reverb`, `echo_delay_ms`, `echo_decay`, `noise_reduction`, `normalize`,
`volume_keyframes` (JSON string of `[{time, value}]`).

---

## JSON shape

Identical keys. Strings for units where YAML allowed bare numbers. Declare
fonts as assets exactly as in YAML:

```json
{
  "schema": "motionrust/v1",
  "project": {
    "name": "X",
    "settings": {"width": 640, "height": 360, "fps": 30, "duration": "3s"}
  },
  "assets": {"f": {"type": "font", "src": "assets/DejaVuSans-Bold.ttf"}},
  "fonts": [{"family": "DejaVu Sans", "weight": 700, "asset": "f"}],
  "compositions": [{"id": "main", "layers": [{"id": "l", "objects": [
    {"id": "t", "type": "text", "text": "HI", "position": [20, 20],
     "style": {"font": "@f", "font_size": 32, "color": "#fff"},
     "animations": [{"property": "opacity", "from": 0, "to": 1,
                     "start": "0s", "duration": "1s"}]}
  ]}]}]
}
```


---

## CLI quick reference

```bash
# all project commands accept repeatable --var name=value
motionrust check   PROJECT [--strict|--permissive] [--var k=v]
motionrust info    PROJECT [--var k=v]         # prints resolved variables + "camera"
motionrust assets  PROJECT
motionrust frame   PROJECT [--composition ID | --timeline ID] [--time 1.5s] [--output f.png]
motionrust render  PROJECT [--composition ID | --timeline ID] [--output DIR] [--mp4]
                   [--codec h264|av1] [--quality 0..10] [--speed 0..10] [--var k=v]
                   [--batch rows.json [--output "out/{name}.mp4"]]
motionrust snapshot PROJECT [--at "0,1.5s,3s" | --range START,END --samples N]
                   [--output DIR] [--format png|jpg] [--json]
motionrust keyframes PROJECT [--json] [--render] [--output DIR]
motionrust lint    PROJECT [--json] [--strict]
motionrust preview PROJECT [--host 127.0.0.1] [--port 4173]
motionrust docs    [TOPIC]   # schema guide expressions variables camera lint preview blocks
motionrust doctor  [PROJECT] [--json]
motionrust catalog [--query Q] [--tag T] [--json]
motionrust add     BLOCK [--output FILE]
```

* `snapshot` defaults: 5 times (0, 25%, 50%, 75%, last frame), output
  `<project>/.motionrust/snapshots/snapshot_<label>_<idx>_t<secs>.png`.
* `keyframes`: absolute first-cycle times (`delay + keyframe time`);
  expression-only tracks with a synthetic long endpoint (e.g. 999s) are skipped.
* `preview`: `/`, `/meta`, `/frame?t=1.5&composition=main&format=jpg|png&scale=0.75`.
* `lint`: exit non-zero on errors; `--strict` also fails on warnings.
* `--batch rows.json`: JSON array of objects (or `{"rows":[...]}`); each key is
  a variable, `name`/`id` (or 1-based index) names output; row values beat `--var`.

## `lint` findings (codes)

| Code | Severity | Meaning / fix |
| :-- | :-- | :-- |
| `missing_asset` | error | local asset path does not exist — fix `src:` or add file |
| `missing_clip_composition` | error | timeline clip references unknown composition |
| `sweep_static` | warning | composition ≥ 3s has no visible motion — add animation/camera/physics or shorten |
| `empty_scene` | warning | no visible drawable objects |
| `object_offscreen` | warning | object box fully outside the canvas |
| `text_no_font` | warning | text has no font and is skipped at render; set `style.font` |
| `text_overflow` | warning | text object's declared box overflows canvas (box-based, not glyph bounds) |
| `text_outside_safe_area` | warning | text box outside the 80% title-safe box |
| `low_contrast` | warning | text-only scene: WCAG contrast below 4.5 (or 3.0 for ≥32px) against background |
| `clip_overlap` | warning | two clips overlap on the same timeline track |
| `zero_length_clip` / `zero_duration_timeline` | warning | empty clip/timeline |

Layout checks skip rotated objects and groups; contrast only runs for
text-only compositions (background is the true backdrop).
