# MotionScript Schema Reference (`motionrust/v1`)

MotionScript is the declarative YAML-based language compiled by MotionRust into a strongly typed intermediate representation (`CompiledProject`) before rendering. The renderer never interprets raw YAML.

> **Full-schema single-file sample:** [`examples/full-schema/video.yaml`](../examples/full-schema/video.yaml)
> (identical copy at [`docs/full-schema-example.yaml`](full-schema-example.yaml), also shipped in the
> `motionrust-video` skill as `references/full-schema-example.yaml`) demonstrates every part of
> this schema in one runnable project passing `validation: strict`. Its assets/README live in
> [`examples/full-schema/`](../examples/full-schema/README.md).

## 1. Project Root (`video.yaml`)

```yaml
schema: motionrust/v1          # Required: motionrust/v1
validation: strict             # Optional: strict (default) | permissive
default_composition: intro     # Optional: defaults to first composition
default_timeline: main         # Optional: defaults to first timeline

project:
  name: "My Video"             # Required, non-empty
  version: "0.1.0"             # Optional
  description: "..."           # Optional
  author: "..."                # Optional
  tags: [promo, motion]        # Optional
  metadata:                    # Optional string key-value map
    aspect: "16:9"
  settings:
    width: 1920                # Required > 0
    height: 1080               # Required > 0
    fps: 60                    # Required > 0
    timebase: "60"             # Optional rational timebase (e.g. "30000/1001", "29.97", "60")
    duration: 5s               # Time unit (s, ms, m, f)
    background: "#10151f"      # Color or $palette_token
    color:
      color_space: srgb        # srgb | linear_srgb | display_p3
      bit_depth: 8             # 8 | 10 | 16
      alpha_mode: straight     # straight | premultiplied
      palette:
        primary: "#38bdf8"
    defaults:                  # Project-wide inheritable defaults
      font: "@heading_font"
      font_size: 42
      color: "#ffffff"
      fill: "#ffffff"
      opacity: 1.0
      anchor: top-left
      pivot: center

assets: { ... }                # Optional project-level assets
fonts: [ ... ]                 # Optional font registry (§10)
components: { ... }            # Optional project-level reusable components
characters: { rigs, characters } # Optional character rigs (§Phase 7)
physics: { ... }               # Optional procedural/physics scene (§Phase 8)
includes:                      # Optional multi-file project (§15)
  - path: "scenes/assets.yaml"
compositions: [ ... ]          # Required, non-empty list (external file or inline)
timelines: [ ... ]             # Optional list of independent timelines
```

Both YAML (`.yaml`/`.yml`) and JSON (`.json`) project files are accepted; the
extension selects the parser. See §15 for JSON caveats.

## 2. Multiple Compositions

Compositions can be referenced from external files or defined inline in `video.yaml`:

```yaml
compositions:
  - id: intro
    file: compositions/intro.yaml
  - id: outro
    name: "Outro"
    duration: 120f
    layers: [ ... ]
```

A composition may override `width`, `height`, `fps`, `duration`, `background`, `color`, and `defaults`.

## 3. Layers

Layers control draw order, visibility, opacity, and blending:

- `id`: unique within the composition
- `name`: human-readable label
- `visible`: `true` (default) or `false`
- `opacity`: `0.0..=1.0` or `0%..=100%`
- `order` (alias `z_index`): integer; layers are stably sorted ascending by `(order, declaration_index)`
- `blend_mode`: `normal` | `multiply` | `screen` | `overlay`
- `locked`: boolean
- `defaults`: layer-level property defaults
- `objects`: list of objects in this layer

Every composition must place its objects inside explicit layers under `layers:`; top-level `objects` at composition level is rejected (`E002`).

## 4. Objects & Hierarchy

Supported `type` values: `rect` (`rectangle`, `shape`), `circle`, `ellipse`, `rounded-rect`, `line`, `polygon`, `star`, `path`, `svg`, `text`, `image`, `sprite`, `group`, `null` (`empty`), `instance`.

Hierarchy can be expressed via:
- Nested `children: [...]` on any object (commonly `group`)
- Explicit `parent: "<object_id>"` reference within the same layer

The compiler validates unique object IDs per composition, verifies `parent` references, rejects cycles, and computes `world_position`, `world_scale`, `world_rotation_deg`, `effective_opacity`, and `effective_visible`.

## 5. Reusable Components & Instances

Components can be declared at project or composition level:

```yaml
components:
  badge:
    params:
      label: { type: string, required: true }
      badge_color: { default: "$primary" }
    defaults:
      font_size: 28
    objects:
      - id: bg
        type: rect
        size: [280px, 64px]
        style: { fill: "{{badge_color}}" }
      - id: caption
        type: text
        text: "{{label}}"
```

Instantiate with `type: instance`, `component: badge`, and `props: { ... }`. Template placeholders `{{param}}` are substituted and child IDs are scoped as `<instance_id>::<child_id>`.

Substitution covers `text`, `src`, `asset`, `style.fill`/`color`/`font`, path
fields, span text/colours/fonts, gradient stop colours, stroke pass colours,
**and animation `expression:` strings, tween `from`/`to` values and keyframe
values** (so block timing can be parameterised with expressions). Typed
geometry/timing fields (`size`, `position`, animation `start`/`duration`) are
not substituted. Built-in blocks live in `blocks/*.yaml` and are listed by
`motionrust catalog`; `motionrust add <block>` writes one for `includes:`.

## 6. Assets & References

Assets can be declared as a map (with full definition or shorthand path string) or a list:

```yaml
assets:
  heading_font:
    type: font   # image | font | video | audio | data | image_sequence | auto
    src: "assets/DejaVuSans-Bold.ttf"
    preload: true
```

Reference assets via `asset: heading_font` on `image`/`sprite` objects or `@heading_font` in `style.font` / `src`.

### Image sequences and sprite sheets

An image sequence is declared with a `%0Nd` filename pattern plus a `sequence` block:

```yaml
assets:
  frames:
    type: image_sequence
    src: "assets/seq/frame_%04d.png"   # zero-padded frame numbering
    sequence:
      start: 1                        # first frame number (default 0)
      count: 6                        # number of frames
      fps: 12                         # playback fps
```

A sprite sheet is a single image sliced into a grid; a `sprite` object references the sheet and animates frames by source time:

```yaml
objects:
  - id: walk
    type: sprite
    asset: sheet            # sprite-sheet image asset
    frame_w: 64             # cell size in pixels
    frame_h: 64
    columns: 4              # 0 = derive from sheet size
    animation:              # flat frame sequence
      frames: [0, 1, 2, 3]
      fps: 8
      loop: true
```

Or a state machine with named states and timed transitions:

```yaml
  - id: char
    type: sprite
    asset: sheet
    frame_w: 64
    frame_h: 64
    columns: 4
    state: idle
    sprite_states:
      - name: idle
        frames: [0, 1, 2, 3]
        fps: 6
        loop: true
      - name: walk
        frames: [4, 5, 6, 7]
        fps: 10
        loop: true
    transitions:
      - from: idle
        to: walk
        after: 1.5s
      - from: walk
        to: idle
        after: 2s
```

Animated GIFs play back by source time automatically when used as an `image` object or a timeline `asset` clip (the frame is chosen from the object/clip source time; static images ignore the timestamp).

## 7. Units

- **Spatial (`Length`)**: `100` or `100px` (pixels), `50%` (percent of parent/canvas), `0.5norm` / `0.5n` / `norm(0.5)` (normalized `0..1` of parent/canvas).
- **Angle (`Angle`)**: `45` or `45deg`, `1.57rad`, `0.25turn`.
- **Time (`TimeValue`)**: `5` or `5s`, `500ms`, `1.5m` / `1.5min`, `150f` / `150frames` (resolved using composition FPS).
- **Opacity**: `0.0..=1.0` or `0%..=100%`.
- **Anchor / Pivot**: `[x, y]`, `{ x, y }`, or presets (`top-left`, `top-center`, `top-right`, `center-left`, `center`, `center-right`, `bottom-left`, `bottom-center`, `bottom-right`, plus the short forms `top`, `left`, `right`, `bottom`, `middle`).
- **Color**: `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r,g,b)`, `rgba(r,g,b,a)`, the named colours `transparent`, `black`, `white`, `red`, `green`, `blue`, `yellow`, `cyan`, `magenta`, `gray`, `grey`, `orange`, `purple`, or a `$palette_token`.
- **Size**: `[w, h]`, `{ width, height }`, or `{ w, h }`.
- **Scale**: a number, a percentage string (`"150%"`), `[sx, sy]`, or `{ x, y }`.

A bare number for a length/angle/time is pixels/degrees/seconds respectively.
`%` and `norm` resolve against the reference box: the parent object's `size`
for children, otherwise the composition `width`/`height`. A few procedural
fields (`vertices`, `gradient.from/to`, radial `center`) resolve against the
**object's own** `size` so hand-drawn art stays in local space.

## 8. Property Defaults & Inheritance

Inheritance order (most specific wins):
1. Object property / `object.style`
2. Parent object `style` / `defaults`
3. Layer `defaults`
4. Composition `defaults`
5. Project `settings.defaults`

Layer `opacity` and parent `opacity` multiply into `effective_opacity`. Layer `visible` and parent `visible` AND into `effective_visible`.

A child's animated parent moves it: the runtime applies the parent's
position/scale/rotation *delta* from its compiled transform to every child at
every frame, so a group (or any object used as a parent) animates as one unit.

## 8b. Animations (`animations:`)

Every object takes a list of property tracks. Each entry is a tween
(`from`/`to`) or a keyframe list; both may carry an `expression` or a
`preset`.

```yaml
animations:
  - property: opacity
    from: 0
    to: 1
    start: 0.2s
    duration: 0.8s
    easing: ease-out

  - property: x
    start: 0s
    duration: 2s
    keyframes:
      - { time: 0s, value: 0, easing: ease-out }
      - { time: 1s, value: 200, easing: linear }
      - { time: 2s, value: 120 }

  - property: rotation
    from: 0
    to: 360
    start: 0s
    duration: 3s
    repeat: infinite            # or an integer
    easing: linear

  - property: scale
    from: 1.0
    to: 1.08
    start: 0s
    duration: 6s
    yoyo: true                  # bounce back and forth

  - preset: slide-in-left       # expands into position + opacity tracks
    start: 0s
    duration: 0.8s
    amount: 120

  - property: y                 # expression instead of keyframes
    start: 0
    duration: 2s
    expression: "20 + 40 * sin(time * 3)"
```

Fields: `property`, `from`, `to`, `keyframes`, `start`, `duration`, `delay`,
`easing`, `repeat` (`infinite` or a count), `yoyo`, `reverse`, `composition`
(`replace` default, `add`, `multiply`), `expression`, `preset` + `amount`.

Animatable properties: `x`, `y`, `position`, `position.x/y`, `width`,
`height`, `size`, `size.width/height`, `scale`, `scale.x/y/z`, `rotation`
(`rotation.x/y/z`), `opacity`, `fill`, `color`, `stroke`, `stroke_width`,
`anchor`, `anchor.x/y`, `path` (SVG path data, resampled for morphs). Camera
properties are animatable inside `compositions[].camera.animate` (see §16).

Easings: `linear` (default), `ease-in`, `ease-out`, `ease-in-out`,
`ease-in-cubic`, `ease-out-cubic`, `ease-in-out-cubic`, `smoothstep`,
`cubic-bezier(x1,y1,x2,y2)`, `step(n)`, `step(n, start)`, `step-start`,
`step-end`, `discrete`/`hold`/`constant`, `hermite`, `catmull-rom`, `spring`,
`damped-oscillation`. An unrecognised easing name degrades to `linear`
silently.

Presets: `fade-in`, `fade-out`, `slide-in-left`, `slide-in-right`,
`slide-in-up`, `slide-in-down`, `pop-in`, `pulse`, `spin`, `bounce-in`,
`shake`.

Expressions read `time`, `t`, `duration`, `progress`, `fps`, `frame`,
`iteration`, `value`, plus audio channels when the composition sets
`audio_react` (`audio.energy`, `audio.mouth_open`, …); project variables are
substituted textually via `${name}` before parsing. Functions: `sin cos tan
asin acos atan atan2 abs sign floor ceil round trunc fract sqrt hypot dist exp
exp2 log log10 log2 deg rad min max pow clamp clamp01 lerp remap step
smoothstep ease_in ease_out ease_in_out mod wrap pingpong noise noise2 fbm
hash hash2 rand random`, with `pi`, `tau`, `e`. `hash`/`hash2`/`rand` are
deterministic PRNG in `[0, 1)`; `noise`/`noise2`/`fbm` are value noise in
`[-1, 1]`.

Expressions are scripts: `let name = value;` bindings (block-scoped `{ ... }`),
`if cond { a } else { b }` / `else if`, ternary `cond ? a : b`, and user
functions `fn name(a, b) = expr;` at the top of the script (bounded recursion
depth 64 + step budget; errors fall back to keyframes). Numbers accept
scientific notation. See `motionrust docs expressions` and
`docs/motionscript-guide.md` §8 for worked examples.

See [`docs/motionscript-guide.md`](motionscript-guide.md) §8 for verified
worked examples.

## 9. 2D Graphics: Shapes, Paints, Strokes and Clipping

All geometry is authored in the object's local coordinate space (origin at the
object's top-left, size from `size`). A 4x4 supersampled software rasterizer
fills and strokes paths with source-over straight-alpha blending.

### Shape geometry

| Property | Applies to | Meaning |
| :--- | :--- | :--- |
| `size: [w, h]` | all shapes | Local bounding box in pixels; paints/patterns sample in this space. |
| `corner_radius: 16px` | `rect`, `rounded-rect` | Rounded corner radius (`radius` is the legacy alias). |
| `sides: 6` | `polygon` | Number of sides (>= 3, default 6), inscribed in `size`. |
| `star_points: 5` | `star` | Number of outer points (>= 3, default 5). |
| `inner_radius: 24px` | `star` | Inner vertex radius (default 45% of the outer radius). |
| `vertices: [[x, y], ...]` | `polygon` | Explicit local-space vertices instead of a regular polygon. |
| `path: "M ..."` | `path` | SVG path data (`M L H V C S Q T A Z`, absolute + relative). |
| `morph_path: "M ..."` | `path` | Target path blended with `path` by the static `morph` factor. |
| `morph: 0.0..=1.0` | `path` | Blend amount between `path` and `morph_path` (baked at compile time). |
| `closed: true` | `path` | Closes open path data. |
| `fill_rule: nonzero\|evenodd` | all shapes | Fill rule (default `nonzero`). |
| `clip_path: "M ..."` | all shapes | Local-space clip applied to fill, strokes and text. |

`morph` requires matching subpath counts and closed flags between `path` and
`morph_path`; mismatches are reported (`E085`) rather than guessed. Animated
path data uses the `path` property (a `PathPoints` animation value) instead.

### Shape modifiers

`modifiers:` is a list of post-processing operations applied to the flattened
shape before painting:

```yaml
modifiers:
  - type: trim_path
    start: 0.25      # fraction of subpath length
    end: 0.75
    offset: 0.0      # optional phase shift, wraps modulo 1
```

Unknown modifier types are diagnosed (`E084`); a reversed or out-of-range trim
is diagnosed (`E089`). Trimming a closed loop produces an open chain; a window
crossing the loop seam is merged into one continuous chain.

### Fills and paints

`style.fill` takes a solid color. `style.gradient` and `style.pattern` take
precedence over it:

```yaml
style:
  fill: "#38bdf8"                  # solid fallback
  gradient:
    type: linear                   # linear (default) | radial
    from: [0px, 0px]               # linear: start point in local space
    to: [200px, 100px]             # linear: end point
    center: [100px, 100px]         # radial: center
    radius: 80px                   # radial: radius
    spread: pad                    # pad (default) | repeat | reflect
    stops:
      - offset: 0.0
        color: "#38bdf8"
      - offset: 1.0
        color: "#7c5cff"
  pattern:
    type: checker                  # checker | stripes
    cell: 12                       # checker cell size (px)
    period: 16                     # stripes: full period (px)
    duty: 0.5                      # stripes: fraction of period in color_a
    angle: 25                      # stripes: rotation in degrees
    color_a: "#f8fafc"
    color_b: "#334155"
    offset: [0px, 0px]             # optional pattern phase offset
```

Gradients and patterns are sampled per sub-sample in local space, so they stay
attached to the shape under translation, scale, rotation and clip. They apply
to every shape type, SVG documents, strokes (via a stroke's own `gradient`),
and images are unaffected.

### Strokes

The legacy single stroke:

```yaml
style:
  stroke: "#38bdf8"
  stroke_width: 4px
  dash: [14px, 8px]
  dash_offset: 0px
  cap: butt          # butt (default) | round | square
  join: miter        # miter (default) | round | bevel
  miter_limit: 4
```

Multiple stroke passes can be layered with `strokes:` (bottom to top). Each
entry accepts `color` or its own `gradient`, plus `width`, `dash`,
`dash_offset`, `cap`, `join`, and `miter_limit`:

```yaml
style:
  strokes:
    - color: "rgba(56, 189, 248, 0.35)"
      width: 9px
      join: round
    - color: "$sky"
      width: 2.5px
      join: round
```

Strokes are rasterized as filled offset outlines, so joins, caps, dashes and
gradients on strokes work uniformly. A stroke with `width: 0` is skipped.

### Images

`type: image` objects draw their decoded raster through the object transform
(anchored at `anchor`, scaled to `size`, rotated by `rotation`), with bilinear
filtering and the same `clip_path` and `opacity` support as shapes.

### Sprites

`type: sprite` objects slice a sprite sheet into a grid and draw one cell at a
time, choosing the cell from the object's source time. Required: `asset` (the
sheet image), `frame_w` and `frame_h` (cell size), and either `animation` (a flat
frame sequence) or `sprite_states` + `state`/`transitions` (a state machine). An
optional `columns` overrides the auto-derived column count.

Sprite cells inherit the object transform (anchor, size, rotation, opacity,
clip_path).

## 10. Typography and Font Registry

### Text style options

| Property | Meaning |
| :--- | :--- |
| `style.font` | Font reference: `@asset_id` or project-relative file path. |
| `style.font_family` + `style.font_weight` | Resolve through the `fonts:` registry (takes priority over `font`). |
| `style.font_fallbacks` | Ordered list of fallback fonts used when the primary font fails to load. |
| `style.font_size` | Glyph size in pixels. |
| `style.color` | Solid glyph color. |
| `style.align` | `left` (default) \| `center` \| `right` within the object's `size` width. |
| `style.letter_spacing` | Extra advance (tracking) between glyphs in pixels. |
| `style.line_height` | Line box multiplier (default `1.2`). |
| `style.wrap` | Wrap text to `style.max_width` or the object's `size` width. |
| `style.max_width` | Explicit wrap width; overrides `size` width when wrapping. |

Text is laid out with real font metrics (kerning within a run, advances,
ascent), rendered as glyph outlines through the vector rasterizer, so rotation,
scale, gradient-free solid color, span colors, text reveals, clipping and
text-on-path all use the same anti-aliased path.

### Rich text spans

`spans:` replaces the plain `text` (setting both emits warning `W089` and the
spans win). Each span may override `color`, `font` (asset/path) and
`font_size`:

```yaml
- id: subheading
  type: text
  position: [48px, 108px]
  spans:
    - text: "Shapes, gradients & "
    - text: "live type"
      color: "$sky"
    - text: "."
  style:
    font_size: 21
    color: "#f8fafc"
```

### Timed reveal

`text_reveal` reveals glyphs progressively against the composition time:

```yaml
text_reveal:
  mode: characters      # characters (default) | words | lines
  start: 0.4s
  duration: 1.4s
```

Glyphs appear in layout order (characters), whole whitespace-delimited words,
or whole lines; progress is clamped to `0..=1`.

### Text on a path

`text_path` places the text baseline along a local-space path, rotating each
glyph to the local tangent. Glyphs that would fall past the end of the path
are omitted. `text_path_offset` shifts the start along the path.

```yaml
- id: curved
  type: text
  text: "TEXT ON A CURVE"
  position: [40px, 432px]
  text_path: "M 0 14 Q 135 -10 270 14"
  text_path_offset: 3px
  style:
    font_size: 19
    letter_spacing: 2
```

### Font registry

`fonts:` registers faces at project level; faces can also be declared on a
composition (composition faces override project faces):

```yaml
assets:
  heading_font:
    type: font
    src: "assets/DejaVuSans-Bold.ttf"

fonts:
  - family: "DejaVu Sans"
    weight: 700              # default 400
    style: normal            # normal (default) | italic
    asset: heading_font      # or `src: "assets/Inter-Bold.ttf"`
```

Resolution picks the face with matching family + weight (closest weight when
exact is absent) and matching style, preferring composition faces over project
faces. Variable fonts expose their `wght` axis through `style.font_weight`.
Unknown families (`E082`), missing/invalid face definitions and duplicate
`(family, weight, style)` faces (`E087`) are diagnosed.

## 11. SVG Documents (`type: svg`)

`type: svg` objects load an SVG document from `src`/`asset` and render its flat
shape elements (`path`, `rect`, `circle`, `ellipse`, `line`, `polygon`,
`polyline`) as vector paths transformed from `viewBox` into the object's
`size`:

```yaml
assets:
  badge_svg:
    type: image
    src: "assets/badge.svg"

- id: badge
  type: svg
  asset: badge_svg
  position: [356px, 46px]
  size: [68px, 68px]
  fill_rule: evenodd
  style:
    gradient:
      type: linear
      from: [0px, 0px]
      to: [68px, 68px]
      stops:
        - { offset: 0.0, color: "#38bdf8" }
        - { offset: 1.0, color: "#7c5cff" }
```

Per-element SVG `fill`/`stroke` attributes are not interpreted in Phase 4 — the
object's own style paints the whole document. Elements that are not flat shapes
(`text`, `image`, `use`, nested `svg`, transforms) are reported as skipped
(`E088`), never silently dropped.

## 12. Validation Modes & Diagnostic Codes

- **Strict (`--strict`, default)**: unknown properties, unknown object types, missing asset files, out-of-range values, and unknown component props are **Errors**.
- **Permissive (`--permissive`)**: non-fatal issues downgrade to **Warnings**; structural errors (cycles, duplicate IDs, missing compositions, invalid dimensions/FPS) remain **Errors**.

| Code | Meaning |
| :--- | :--- |
| `E001` | Unsupported schema version (only `motionrust/v1` is accepted) |
| `E002` | Unknown YAML property |
| `E003`–`E009` | Invalid project name, dimensions, FPS, duration, or color config |
| `E010`–`E015` | Composition list/ID/file errors |
| `E020`–`E023` | Asset file missing, duplicate ID, invalid kind, or unknown reference |
| `E030`–`E034` | Component missing, cycle, missing required prop, or unknown prop |
| `E040`–`E044` | Duplicate layer/object ID, unknown parent, parent cycle, bad blend mode |
| `E050`–`E055` | Unknown object type, negative size, missing image/text, bad timing/opacity |
| `E060`–`E070` | Duplicate timeline/track/clip/marker/event ID, invalid timebase/loop/range/clip ref, cyclic timeline |
| `E080` | Invalid SVG path data or unreadable/invalid SVG document |
| `E081` | Invalid gradient or pattern definition |
| `E082` | Unknown font family, or font registry face without `src`/`asset` |
| `E083` | Invalid or missing shape geometry (explicit path data / vertices / morph on an unsupported type, missing path on a `path`/`svg` object) |
| `E084` | Unknown shape modifier type |
| `E085` | Invalid morph path (mismatched subpath count / closed flags) or fill rule |
| `E086` | Invalid style/text/pattern option (cap, join, spread, pattern type/colors, text alignment, letter spacing, line height, reveal or text-path misuse) |
| `E087` | Duplicate font registry face `(family, weight, style)` |
| `E088` | Unsupported SVG element skipped (with the element names listed) |
| `E089` | Invalid trim range or trim modifier arguments |
| `E090` | Invalid effect (missing required field, unknown field, out-of-range parameter, bad `animate` keyframe times) |
| `E093` | `audio_react.src` file does not exist |
| `E100` | An `include` file declares an unsupported schema |
| `E101` | Warning: an include redefines an asset/component/composition/timeline id |
| `W001` | Unknown `validation:` value, falling back to strict |
| `W089` | Both `text` and `spans` set on a text object (`spans` wins) |

## 13. Timeline Engine (`timelines:`)

Projects can declare one or more independent timelines, and compositions can embed a `timeline:` block for nested composition timelines:

```yaml
default_timeline: main

timelines:
  - id: main
    name: "Main Sequence"
    timebase: "30000/1001"     # Rational timebase or numeric FPS ("24", "29.97", "60", "ntsc")
    duration: 10s
    range: { start: 0s, end: 10s }
    work_area: { start: 1s, end: 8s }
    loop_mode: none            # none | loop | ping_pong | hold
    reverse: false
    markers:
      - id: beat1
        name: "Beat 1"
        time: 2s
        duration: 0.5s         # Optional range marker duration
    events:
      - id: cue_title
        name: "show_title"
        time: 1.5s
        payload: { section: "intro" }
    tracks:
      - id: base
        order: 0
        opacity: 1.0
        blend_mode: normal
        clips:
          - id: intro_clip
            composition: intro
            start: 0s
            duration: 4s       # Or `end: 4s`
            offset: 0.5s       # Source in-point (or `in_point` / `out_point`)
            trim_start: 0s
            trim_end: 0s
            speed: 1.0         # Alias: `time_scale`
            reverse: false
            loop_mode: none    # none | loop | ping_pong | hold
            loop_count: 2      # Optional max loops
            freeze_frame: 1.5s # Optional whole-clip freeze timestamp
            freeze_ranges:
              - { at: 2s, duration: 0.5s, source_time: 1.5s }
            time_remap:
              - { at: 0s, source_time: 0s, easing: ease-in-out }
              - { at: 2s, source_time: 3s, easing: linear }
              - { at: 4s, source_time: 1s }
```

Clip sources support `composition: <id>`, `timeline: <id>` (nested timelines), `composition: <id>` + `layer: <layer_id>`, `asset: <id>`, or `color: <color>`. Overlapping clips on the same track are both active and sorted deterministically by `(order, declaration_index, id)`.



## 14. Asset pipeline API (Phase 5)

The public Rust module `motionrust::asset` provides reusable asset primitives:

- `AssetManager::new(project_file, memory_budget_bytes)` resolves local paths relative to the project directory and rejects paths escaping that directory.
- `load` decodes PNG, JPEG, WebP and GIF still frames to RGBA and caches them by canonical path. File modification time and length invalidate stale entries; least-recently-used entries are evicted to honor the byte budget.
- `preload`, `thumbnail`, `cached_bytes`, `cache_entries` and `clear` manage resources.
- `ImageFit::{Contain,Cover,Fill,None}` provides aspect-preserving contain, centered cover crop, stretch and native-size output.
- `SpriteSheet::grid` slices a regular atlas; `SpriteSheet::from_rects` accepts explicit frame rectangles.
- `SpriteAnimation` deterministically selects frames at arbitrary timestamps with once, loop and ping-pong playback.
- `load_gif_frames` decodes GIF frames and their per-frame delay.
- Remote loading is disabled by default. Applications must explicitly install a `RemoteAssetLoader`; the core does not make network requests.

Example:

```rust
use motionrust::asset::{AssetManager, ImageFit, SpriteAnimation, SpriteLoop, SpriteSheet};

let mut assets = AssetManager::new("project/video.yaml", 256 * 1024 * 1024)?;
let atlas = assets.load("assets/character.png")?;
let sheet = SpriteSheet::grid(atlas, 8, 4)?;
let playback = SpriteAnimation {
    fps: 12.0,
    loop_mode: SpriteLoop::PingPong,
    start_seconds: 0.0,
};
let frame_index = playback.frame_index(1.25, sheet.frames.len())?;
let frame = sheet.frame(frame_index).unwrap();
let thumbnail = AssetManager::fit(&frame, 256, 256, ImageFit::Contain)?;
# Ok::<(), anyhow::Error>(())
```

The Phase 5 Rust API is available independently of the renderer. Automatic YAML sprite-state-machine compilation, animated-image timeline integration, and render-path cache wiring remain integration work; unsupported asset types are not silently treated as implemented.


## Phase 6: Compositing and Effects

A composition may declare an ordered effect stack. Effects execute after all layers have been rasterized, in declaration order:

```yaml
compositions:
  - id: main
    effects:
      - type: gaussian_blur
        radius: 2.0
      - type: hue_saturation
        hue_degrees: 12
        saturation: 1.1
        brightness: 0.0
      - type: vignette
        amount: 0.35
        radius: 0.45
        softness: 0.4
      - type: grain
        amount: 0.025
        seed: 42
```

Effect types and parameters. **Every listed parameter is required** — a
missing one is `E090`. Colour parameters are 4-element `[r,g,b,a]` arrays.

| Type | Parameters |
|---|---|
| `gaussian_blur` | `radius` |
| `motion_blur` | `angle_degrees`, `distance`, `samples` (2..=32) |
| `drop_shadow`, `inner_shadow` | `dx`, `dy`, `blur`, `color: [r,g,b,a]`, `opacity` |
| `glow` | `radius`, `color: [r,g,b,a]`, `intensity` |
| `hue_saturation` | `hue_degrees`, `saturation`, `brightness` |
| `exposure` | `stops` |
| `contrast` | `amount`, `pivot` (0..=1) |
| `vignette` | `amount`, `radius`, `softness` (> 0) |
| `grain` | `amount`, `seed` (deterministic) |
| `pixelate` | `block_size` (>= 1) |
| `wave_distortion` | `amplitude`, `wavelength`, `phase`, `horizontal` (bool) |
| `rim_light` | `angle_degrees`, `width`, `color: [r,g,b,a]`, `intensity` (0..=1) |
| `soft_shadow` | `dx`, `dy`, `blur`, `color: [r,g,b,a]`, `opacity` (0..=1) |
| `directional_fade` | `angle_degrees`, `span`, `color: [r,g,b,a]` |
| `chromatic_aberration` | `amount`, `angle_degrees` |
| `displacement_map` | `amount`, `seed` (deterministic procedural displacement) |

Minimal valid stacks:

```yaml
effects:
  - { type: grain, amount: 0.02, seed: 1 }
  - { type: vignette, amount: 0.3, radius: 0.5, softness: 0.4 }
  - { type: glow, radius: 4, color: [255, 255, 255, 128], intensity: 1.0 }
  - { type: drop_shadow, dx: 4, dy: 6, blur: 8, color: [0, 0, 0, 160], opacity: 0.6 }
```

An effect may animate supported scalar properties with a keyframe list (times are seconds and must be strictly increasing):

```yaml
effects:
  - type: gaussian_blur
    radius: 0
    animate:
      radius:
        - { time: 0.0, value: 0.0 }
        - { time: 1.0, value: 8.0 }
```

The Rust API additionally exposes effect automation keyframes, compositing graph nodes (source, composite, mask, effects, transition), graph cycle/reference validation, and per-evaluation memoization. The CPU backend is built in. `GpuEffectBackend` is the adapter contract for a future wgpu/Vulkan/Metal implementation; no hardware backend is bundled.

### Per-object effects

Any object accepts its own ordered `effects:` stack. The object is rendered into
an isolated layer, the effect chain is applied, then the result is composited
back — so a blur, glow or rim light on one object never touches its neighbours:

```yaml
- id: face
  type: path
  path: "M 140 0 C 205 0, 250 52, 250 118 ... Z"
  size: [280, 320]
  effects:
    - type: rim_light
      angle_degrees: -140
      width: 16
      color: [255, 246, 232, 255]
      intensity: 0.85
    - type: directional_fade
      angle_degrees: 90
      span: 0.42
      color: [30, 20, 34, 150]
  style:
    gradient:
      type: radial
      center: [120, 110]
      radius: 210
      stops:
        - { offset: 0.0, color: "#f2ddc4" }
        - { offset: 1.0, color: "#b8946f" }
```

`rim_light` and `directional_fade` are the "fake 3D" workhorses: the former
paints a directional highlight along the alpha silhouette so flat art reads as
a lit volume; the latter grounds a character with an ambient falloff.

## 12b. Blend modes

`blend_mode` is accepted on objects, layers, and tracks. All fourteen modes use
the same compositor maths: `normal`, `multiply`, `screen`, `overlay`, `darken`,
`lighten`, `add` (`plus`/`linear-dodge`), `subtract`, `difference`, `exclusion`,
`hard-light`, `soft-light`, `color-dodge`, `color-burn`.

An object-level mode wins over its layer's mode; the layer's mode wins over a
timeline track's mode. Objects with a non-`normal` mode (or any effect stack)
are isolated before compositing.



## Phase 7 — Character rigs and controllers

Character rigs are declared at project level:

```yaml
characters:
  rigs:
    - id: hero
      bones:
        - { id: root, length: 0, position: { x: 0, y: 0 } }
        - { id: upper_arm, parent: root, length: 30, position: { x: 0, y: -20 } }
        - { id: forearm, parent: upper_arm, length: 24, position: { x: 30, y: 0 } }
        - { id: hand, parent: forearm, length: 8, position: { x: 24, y: 0 } }
      ik:
        - id: reach
          root: upper_arm
          mid: forearm
          end: hand
          target: { x: 120, y: 80 }
      clips:
        - id: idle
          duration: 1.0
          looped: true
          tracks:
            - bone: upper_arm
              keyframes:
                - { time: 0, rotation: 0 }
                - { time: 1, rotation: 12 }
      states:
        - id: idle
          clip: idle
          transitions:
            - { to: wave, at: 1.0, duration: 0.2 }
        - id: wave
          clip: wave
      expressions:
        happy: { mouth_open: 0.2 }
      visemes:
        A: { mouth_open: 1.0 }
  characters:
    - id: player
      rig: hero
      position: { x: 100, y: 200 }
      state: idle
      expression: happy
      viseme: A
      ik_targets:
        reach: { x: 130, y: 70 }
      follow: { target: { x: 150, y: 200 }, stiffness: 2.0 }
      look_at: { target: { x: 220, y: 120 }, bone: root }
      controller: { move_speed: 80, acceleration: 300, gravity: 900, jump_speed: 260, ground_y: 0 }
      input: { horizontal: 1, jump: false }
      jump_at: 1.5
```

Transition `at` values are elapsed seconds since entering the current state; `duration` is the crossfade duration. A rig may also define a sprite atlas, weighted meshes, and named expressions/visemes. IK targets can be overridden per instance.

### Skinned meshes with texture and deformation

A mesh can carry a texture (real character art) and named deformations driven by
expression channels, which is how a mouth opens or an eyelid closes without
re-rigging geometry:

```yaml
meshes:
  - id: lip_lower
    texture: "art/lips.png"     # rig-relative; vertices map via `uv`
    layer: 22                   # draw order within the rig
    color: [168, 74, 84, 255]   # used when `texture` is absent
    vertices:
      - { position: { x: -44, y: 30 }, weights: [{ bone: root, weight: 1 }], uv: [10, 40] }
      - { position: { x: 44, y: 30 },  weights: [{ bone: root, weight: 1 }], uv: [54, 40] }
      - { position: { x: 44, y: 40 },  weights: [{ bone: root, weight: 1 }], uv: [54, 50] }
      - { position: { x: -44, y: 40 }, weights: [{ bone: root, weight: 1 }], uv: [10, 50] }
    triangles: [[0, 1, 2], [0, 2, 3]]
    deform:
      - channel: mouth_open
        offsets:
          - [0, 0, 26]   # [vertex_index, dx, dy] scaled by the channel value
          - [1, 0, 26]
          - [2, 0, 26]
          - [3, 0, 26]
```

Meshes render as filled, bilinearly filtered triangles (textured when `texture`
is present, flat-shaded with `color` otherwise). Set `debug_bones: true` on the
rig to overlay the skeleton while rigging.

### Automatic lip-sync

An instance can drive its facial channels from an audio track. The track is
decoded and analysed at render time (RMS loudness, zero-crossing brightness and
low-band ratio), producing `mouth_open`, `mouth_wide`, `mouth_round` and
`energy` channels every frame:

```yaml
characters:
  - id: speaker
    rig: face_rig
    position: { x: 360, y: 300 }
    lip_sync:
      src: "voiceover.wav"    # project-relative
      fps: 30                  # analysis frame grid
      offset_seconds: 0.0      # shift the track against the animation clock
      duration_seconds: 0      # 0 = full file
      gain: 1.15               # overall channel strength
```

The derived channels override the matching entries in the rig's expressions, so
`head`, `brow` and other bones/channels keep their authored values. Derived
channels are also available to every animation expression in the same
composition when `audio_react` is set on the composition:

```yaml
compositions:
  - id: head
    audio_react:
      src: "voiceover.wav"
      fps: 30
      gain: 1.15
    objects:
      - id: brow_l
        type: path
        animations:
          - property: position.y
            expression: "-160 - 3.2 * max(0, audio.energy)"
```

Expressions see both namespaced and bare names: `audio.energy`,
`audio.mouth_open`, `audio.mouth_wide`, `audio.mouth_round`, and the aliases
`energy`, `mouth_open`, `mouth_wide`, `mouth_round`.


## Phase 8 — Physics and procedural motion

```yaml
physics:
  fixed_dt: 0.016666667
  substeps: 2
  gravity: { x: 0, y: 420 }
  wind: { x: 7, y: 0 }
  turbulence: 8
  seed: 1234
  checkpoint_interval: 24
  noise_fields:
    - { id: wind_noise, scale: 0.02, strength: 5, speed: 0.25, seed: 91 }
  bodies:
    - id: floor
      body_type: fixed
      shape: { box: { half_width: 320, half_height: 10 } }
      position: { x: 320, y: 340 }
    - id: ball
      body_type: dynamic
      shape: { circle: { radius: 16 } }
      position: { x: 100, y: 60 }
      mass: 1
      restitution: 0.7
  joints:
    - { a: body_a, b: body_b, kind: revolute }
  springs:
    - { a: body_a, b: body_b, stiffness: 20, damping: 2 }
  emitters:
    - id: sparks
      origin: { x: 200, y: 120 }
      burst: 30
      rate: 4
      lifetime: 2
      speed: 70
      spread_degrees: 120
      gravity: { x: 0, y: 40 }
      collision_y: 330
      restitution: 0.3
  flocks:
    - id: birds
      count: 16
      bounds: [0, 0, 640, 360]
      speed: 30
      neighbor_radius: 50
  ropes:
    - id: rope
      points: [{ x: 10, y: 10 }, { x: 20, y: 20 }, { x: 30, y: 30 }]
  cloths:
    - id: cloth
      origin: { x: 20, y: 20 }
      columns: 8
      rows: 6
      spacing: 10
      pinned: [[0, 0], [0, 1]]
  paths:
    - id: guide
      points:
        - { time: 0, position: { x: 10, y: 10 } }
        - { time: 1, position: { x: 100, y: 50 } }
```

Rapier 2D handles rigid-body dynamics, collision detection/response and fixed/revolute/prismatic joints. MotionRust adds springs, deterministic particle emitters that collide with rigid-body shapes and floor planes, coherent seeded noise fields, flocking, Verlet rope/cloth solvers, Catmull-Rom paths and bounded resumable frame/checkpoint caches. Cache instances are scoped to a compiled composition/physics scene.


## Phase 9 — Video and audio media assets

Video and audio are declared in the normal project asset registry and placed on ordinary timeline tracks. The existing timeline evaluator maps source timestamps for trim, offset, speed, reverse, loop, freeze and time remapping.

~~~yaml
assets:
  footage:
    type: video
    src: assets/footage.mp4
    metadata:
      fit: contain
      x: "0"
      y: "0"
      width: "100%"
      height: "100%"
      rotation_degrees: "0"
      opacity: "1"
      video_fade_in: "0.25"
      video_fade_out: "0.25"
      brightness: "0"
      contrast: "0"
      saturation: "1"
      hue_degrees: "0"
      audio: "false"
  narration:
    type: audio
    src: assets/narration.mp3
    metadata:
      role: voiceover
      volume: "0.9"
      gain_db: "0"
      pan: "0"
      fade_in: "0.2"
      fade_out: "0.3"
      volume_keyframes: '[{"time":0,"value":0},{"time":0.2,"value":1},{"time":3,"value":0}]'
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
~~~

Place media clips like any other source clip:

~~~yaml
timelines:
  - id: master
    duration: 5s
    tracks:
      - id: footage_track
        order: 0
        clips:
          - { id: footage_clip, asset: footage, start: 0s, duration: 5s }
      - id: narration_track
        order: 10
        clips:
          - { id: narration_clip, asset: narration, start: 0.2s, duration: 4.5s, offset: 1s, speed: 1.0 }
~~~

### Video runtime

The FFmpeg/ffprobe backend probes dimensions, duration, average/nominal frame rates and VFR status. Seeking is timestamp-based; VFR timestamps are not rounded to a guessed constant frame index. CFR sources use a persistent sequential FFmpeg decoder per asset; VFR sources use timestamp seeks. Decoded frames are cached in a bounded LRU with configurable frame and byte budgets. Video clips render in timeline track/clip order, using contain/cover/fill, position, size, rotation, opacity, fades, brightness, contrast, hue and saturation. Overlapping video clips on the same track receive automatic crossfades; explicit video_fade_in/video_fade_out metadata overrides inferred overlap fades. create_video_proxy creates H.264/AAC editorial proxies.

### Audio runtime

Audio clips are decoded and mixed by FFmpeg filter graphs. Start positions are quantized to the configured sample rate and applied using sample-based delay, not millisecond rounding. Timeline speed uses chained FFmpeg atempo filters; reverse playback uses areverse; looping uses FFmpeg input looping. Overlapping clips on the same track crossfade automatically, with explicit asset fade_in/fade_out taking precedence.

Supported audio controls include gain/track opacity, volume keyframes, stereo pan, pitch shift, fades, low/high-pass filters, three-band EQ, compressor, limiter, echo/reverb, FFmpeg afftdn noise-reduction and loudnorm. Voiceover audio automatically drives sidechain compression on the music bus. Video assets can contribute embedded audio by setting metadata audio: "true".

AudioRenderConfig supports 8–192 kHz and mono, stereo, 2.1, quad, 5.1 or 7.1 layouts. render_audio_timeline writes 48 kHz stereo PCM WAV by default; render_audio_timeline_with_config selects another supported layout and sample rate. encode_audio/export_audio_timeline encode WAV, MP3, AAC/M4A, OGG or FLAC. waveform_peaks returns normalized waveform bins and analyze_audio reports mean/max level and integrated loudness where FFmpeg exposes it.

### Export and external requirements

~~~bash
cargo run -- check examples/talking-head/talking_head.yaml
cargo run -- render examples/talking-head/talking_head.yaml --timeline main --output output/talking-head --mp4
~~~

The render command writes audio_mix.wav when the selected timeline has audio assets and muxes it into final.mp4 as AAC while stream-copying the H.264 video. FFmpeg and ffprobe must be on PATH; available codecs and filters depend on the installed build. The Rust engine does not bundle codecs.

> The *video-only* encoder is in-process: H.264 (`rusty_h264` + `muxide`, the
> default `h264` feature), or AV1 (`rav1e` + `mp4_muxer`, opt-in via `av1`).
> Muxing an audio mix needs FFmpeg, so a timeline with
> audio yields **`final_with_audio.mp4`**; the silent `final.mp4` remains
> alongside it. See §15.4 below.

## 15. Project files, JSON, and multi-file `includes:`

### 15.1 Accepted file formats

`.yaml`/`.yml` and `.json` are both accepted as the project entrypoint; the
extension selects the parser and the schema is identical:

```json
{
  "schema": "motionrust/v1",
  "project": {
    "name": "Demo",
    "settings": {"width": 1280, "height": 720, "fps": 30, "duration": "5s"}
  },
  "compositions": [
    {"id": "main", "layers": [{"id": "l", "objects": [
      {"id": "box", "type": "rect", "position": [40, 40], "size": [200, 120],
       "style": {"fill": "#38bdf8"},
       "animations": [{"property": "x", "from": 40, "to": 900,
                       "start": "0s", "duration": "3s", "easing": "ease-out"}]}
    ]}]}
  ],
  "default_composition": "main"
}
```

- Time and length values may be strings (`"3s"`, `"40px"`, `"50%"`) or numbers
  (seconds / pixels).
- **External composition files** referenced by `compositions[].file` are
  parsed as YAML even in a JSON project.
- `includes:` inside a JSON project currently fails to parse; inline the
  content or keep the project in YAML.

### 15.2 `includes:` (multi-file projects)

```yaml
schema: motionrust/v1
project:
  name: "Big Film"
  settings: {width: 1920, height: 1080, fps: 30, duration: 30s}
includes:
  - path: "scenes/environment.yaml"
  - path: "scenes/assets.yaml"
compositions:
  - id: main
    layers: [ ... ]
```

An included file is another MotionScript document. Only these top-level
sections merge: `assets`, `fonts`, `components`, `compositions`, `timelines`.
The include's own `project:`, defaults and `default_*` keys are ignored, and
the main project wins on map-key collisions (`E101` warning).

> ⚠️ **Paths:** an include's `src` paths resolve against the **main project's**
> directory, not the include's own folder (verified). When includes live in a
> subfolder, write paths from the project root, e.g.
> `src: "scenes/art/plate.jpg"`.

Resolution runs up to 8 levels deep. An include that declares a schema other
than `motionrust/v1` is rejected (`E100`).

### 15.3 CLI surface

| Command | Purpose |
| :-- | :-- |
| `motionrust check PROJECT [--strict\|--permissive]` | Parse, validate, compile. Prints `OK: name (N compositions, M timelines, K assets)`; non-zero exit on errors. |
| `motionrust info PROJECT` | Canvas, fps, timebase, duration, asset count, and a summary per composition/timeline. |
| `motionrust assets PROJECT` | Table of assets: id, kind, preload, src, resolved path (`(MISSING)` when absent). |
| `motionrust frame PROJECT [--composition ID \| --timeline ID] [--time 1.5s] [--output out.png]` | Render one PNG (`--composition`/`--timeline` are mutually exclusive). |
| `motionrust render PROJECT [--composition ID \| --timeline ID] [--output DIR] [--mp4] [--quality 0..10] [--speed 0..10]` | PNG sequence (`frame_000000.png`, …) into `DIR` (default `<project>/output`); `--mp4` streams frames into `final.mp4`. |
| `motionrust snapshot PROJECT ...` | Render review snapshots at `--at 0,1.5s` or `--range START,END [--samples N]` into `--output DIR` (default `.motionrust/snapshots`), `--json`. |
| `motionrust keyframes PROJECT ...` | List keyframe times per composition/object/property; `--render` writes frames at each unique time. |
| `motionrust lint PROJECT ... [--json] [--strict]` | Audit missing assets, static scenes, off-screen/overflowing objects, title-safe text, low contrast, timeline overlaps. |
| `motionrust preview PROJECT [--port 4173] ...` | Serve a live viewer (scrubber, play/pause, view selector) with on-demand frame rendering. |
| `motionrust docs [TOPIC]` | Print built-in docs (`schema`, `guide`, `expressions`, `variables`, `camera`, `lint`, `preview`, `blocks`). |
| `motionrust doctor [PROJECT] [--json]` | Check version, `video` feature, FFmpeg/FFprobe on PATH and project compilation. |
| `motionrust catalog [--query Q] [--tag T] [--json]` | List built-in reusable blocks (`blocks/*.yaml`). |
| `motionrust add BLOCK [--output FILE]` | Write a built-in block file for `includes:`. |

All project commands accept repeatable `--var NAME=VALUE` overrides;
`render --batch rows.json` renders one variant per JSON row (output may be a
`{key}` template or a directory). See `motionrust docs variables`.

`--time` accepts `0`, `1.5s`, `500ms`, `1.5m`, `90f`, `90frames` (bare number
= seconds). `--codec` defaults to `h264` (`av1` requires `--features av1`).
`--quality`/`--speed` default `8` and apply only with `--mp4`; `--quality`
maps to H.264 bitrate or the AV1 quantizer, `--speed` is the AV1 preset.

### 15.4 Build features and export behaviour

| Feature | Effect |
| :-- | :-- |
| default | `h264` — includes the pure-Rust H.264/MP4 encoder for `--mp4` |
| `video` | shared marker for the in-process MP4 encoder (enabled by `h264`/`av1`) |
| `h264` | pure-Rust H.264 encoder (`rusty_h264-encoder`, `muxide`) — default |
| `av1` | add the pure-Rust AV1 encoder (`rav1e`, `mp4_muxer`) |

`--mp4` on a build without the feature fails with:
`--mp4 requires the 'video' feature: build with default features (cargo build --release) or cargo build --release --features video`.

Both codecs use 4:2:0 and require **even** canvas dimensions. Rendering a timeline whose
tracks include audio also writes `audio_mix.wav` and muxes it as AAC into
`final_with_audio.mp4`.

### 15.5 Audio-reactivity (`audio_react:`)

A composition can expose derived audio channels to every `expression`:

```yaml
compositions:
  - id: head
    audio_react:
      src: "voice.wav"     # project-relative
      fps: 30              # analysis frame grid
      gain: 1.0
      offset: 0s
      duration: 0s         # 0 = whole file
    layers: [ ... ]
```

Channels: `audio.energy`, `audio.mouth_open`, `audio.mouth_wide`,
`audio.mouth_round` (also bare: `energy`, `mouth_open`, …). The source is
analysed with FFmpeg at render time; a missing file is `E093`.

## 16. Project variables, scripting, camera & tooling

### Variables & batch render

```yaml
variables:
  headline: "Roadmap 2027"
  accent: "#f59e0b"
  budget: 42
```

`${name}` placeholders are substituted in every string scalar after `includes:`
are merged and before parsing (text, colors, asset paths, `expression:` strings,
`from:`/`to:` values). `$${name}` escapes to a literal `${name}`. Unknown
placeholders are compile errors (`E110`). Override defaults with
`--var name=value` or render variants with
`motionrust render PROJECT --batch rows.json [--output "out/{name}.mp4"]`.
List form `variables: [{id, default, type}]` is also accepted.

### Expressions & scripting

Expression strings support `let name = expr;` bindings inside `{ ... }` blocks,
`if cond { a } else { b }` / `else if`, user functions
`fn name(a, b) = expr;` (recursion bounded by depth 64 and a step budget), and
extra builtins: `asin acos atan atan2 sign fract trunc hypot dist exp2 log log10
log2 deg rad step remap clamp01 wrap pingpong mod ease_in ease_out ease_in_out
hash hash2 rand noise2 fbm`; `min`/`max` accept 2+ arguments. See
`motionrust docs expressions`.

### Composition camera

```yaml
compositions:
  - id: main
    camera:
      projection: 2d           # 2d (default) | perspective (native 3D pass)
      zoom: 1.1
      target: [480, 270]       # alias: center (2D); [x,y,z] in 3D
      position: [0, 0]         # pan offset px (2D); [x,y,z] in 3D
      rotation: 0              # roll degrees around target (2D); [rx,ry,rz] in 3D
      fov: 45                  # used by the perspective 3D camera; ignored in 2D
      animate:
        - {property: camera.zoom, from: 1.0, to: 1.3, start: 0s, duration: 4s, easing: ease-in-out}
```

With the default `projection: 2d`, the camera applies a post-scene view
transform to the rendered composition and to composition clips in timelines.
Animatable: `camera.zoom`, `camera.fov`, `camera.position(.x/.y/.z)`,
`camera.target(.x/.y/.z)`, `camera.rotation(.x/.y/.z)`. Identity cameras are a
zero-cost no-op. Invalid zoom is `E111`. With `projection: perspective`, the
evaluated camera drives the native 3D pass (see §17); additional 3D fields are
`near`, `far`, `sky`, `sky_density`, `sky_seed`, `sky_nebula`, `bloom`,
`bloom_threshold`, `bloom_radius`, `exposure` and `ssaa`. Invalid 3D camera
values are `E112`.

### Scripting/components note

Component `{{param}}` substitution now also covers animation `expression:`
strings, tween `from`/`to` values and keyframe values, so blocks can be
parameterized by timing (`start`, `seconds`, …) via expressions.

### Built-in blocks, docs & QA tooling

* `motionrust catalog [--query Q] [--tag T] [--json]` lists the 9 built-in
  component blocks (`blocks/*.yaml`: `title-card`, `lower-third`, `stat-card`,
  `caption-pill`, `progress-bar`, `quote-card`, `cta-pill`, `chapter-card`,
  `glow-orb`); `motionrust add <block> [--output FILE]` writes one for
  `includes:`. Text blocks require a project font
  (`project.settings.defaults.font: "@font"` + font asset).
* `motionrust docs [TOPIC]` prints built-in topics: `schema`, `guide`,
  `expressions`, `variables`, `camera`, `3d`, `lint`, `preview`, `blocks`.
* `motionrust doctor [PROJECT] [--json]` checks version, `video` feature,
  FFmpeg/FFprobe and project compilation.
* `motionrust snapshot`/`keyframes`/`lint`/`preview` — see `docs/schema.md`
  §15.3 and `motionrust docs lint|preview`.

## 17. Native 3D rendering (Phase 1)

`camera.projection: perspective` enables the native CPU 3D pass in
`src/three_d/`. It adds three opt-in schema pieces while keeping
`motionrust/v1` strict validation:

* `objects[].type: mesh` with a `mesh:` block: `primitive` (`sphere`, `box`,
  `plane`, `torus`, `ring`, `cylinder`, `cone`, `disc`) + dimensions, or inline
  `vertices`/`faces`/`uvs`; `mesh.material` selects a procedural `pattern`
  (`solid`, `noise`, `bands`, `earth`, `mars`, `rock`, `sun`, `rings`) with
  palette, storm spot, emission, roughness/specular, atmosphere and texture
  resolution fields.
* `objects[].type: light` with a `light:` block: `kind` (`point`, `directional`,
  `ambient`), `color`, `intensity`, `range`, `direction`.
* `camera`: `projection` (`2d` | `perspective`), `fov` (3D), `near`, `far`,
  `sky` (`none` | `stars` | `space`), `sky_density`, `sky_seed`, `sky_nebula`,
  `bloom`, `bloom_threshold`, `bloom_radius`, `exposure`, `ssaa`.

3D object transforms accept 3 components: `position: [x, y, z]`,
`scale: [sx, sy, sz]`, `rotation: [rx, ry, rz]`. Animations use
`position.x/y/z`, `rotation.x/y/z`, `scale.x/y/z` with the standard tween,
keyframe and `expression:` track forms. See `motionrust docs 3d` or
`docs/3d.md` for the full guide and `examples/3d-solar-system/` for a complete
procedural solar-system project. Invalid camera values are `E112`; invalid
mesh/light blocks are `E113`.
