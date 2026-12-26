# MotionRust cookbook — recipes that render

> Need the whole grammar at once? `references/full-schema-example.yaml` is a
> single strict-valid project covering every feature (runnable copy with tiny
> placeholder assets in `examples/full-schema/`).

Every snippet below was rendered with the shipped binary. Numbers (positions,
sizes, timings) are real and chosen to work on the stated canvas. Adjust
proportionally for other sizes.

---

## 0. Project skeleton you can always fall back on

```yaml
schema: motionrust/v1
validation: strict

project:
  name: "Recipe"
  settings:
    width: 1280
    height: 720
    fps: 30
    duration: 8s
    background: "#0b1020"
    color:
      palette:
        bg: "#0b1020"
        panel: "#16233f"
        ink: "#f8fafc"
        sky: "#38bdf8"
        accent: "#f59e0b"

assets:
  display: {type: font, src: "assets/DejaVuSans-Bold.ttf", preload: true}

fonts:
  - {family: "DejaVu Sans", weight: 700, asset: display}

compositions:
  - id: main
    layers: []
```

Verify: `motionrust check video.yaml` → `OK: Recipe (1 compositions, 0 timelines, 1 assets)`.

---

## 1. Title card with timed character reveal

```yaml
compositions:
  - id: main
    layers:
      - id: bg
        objects:
          - {id: panel, type: rect, position: [0, 0], size: [1280, 720],
             style: {fill: "$bg"}}
          - id: glow
            type: ellipse
            anchor: center
            position: [640, 300]
            size: [900, 520]
            opacity: 0.35
            style:
              gradient:
                type: radial
                center: [50%, 50%]
                radius: 60%
                stops:
                  - {offset: 0.0, color: "$sky"}
                  - {offset: 1.0, color: "#38bdf800"}
      - id: type
        objects:
          - id: title
            type: text
            text: "MOTIONRUST"
            anchor: center
            position: [640, 340]
            text_reveal: {mode: characters, start: 0.5s, duration: 1.4s}
            style: {font: "@display", font_size: 110, color: "$ink", letter_spacing: 8}
            animations:
              - {property: scale, from: 1.12, to: 1.0, start: 0.3s, duration: 1.6s, easing: ease-out}

          - id: subtitle
            type: text
            text: "declarative video in pure rust"
            anchor: center
            position: [640, 420]
            style: {font: "@display", font_size: 28, color: "$sky", letter_spacing: 4}
            animations:
              - {property: opacity, from: 0, to: 1, start: 1.6s, duration: 0.9s, easing: ease-out}
              - {property: y, from: 444, to: 420, start: 1.6s, duration: 0.9s, easing: ease-out}
    effects:
      - {type: vignette, amount: 0.38, radius: 0.5, softness: 0.5}
      - {type: grain, amount: 0.02, seed: 3}
```

Key detail: `anchor: center` + `position: [640, 340]` centres the text. Without
`anchor: center` the text starts at that pixel and runs right.

---

## 2. Kinetic typography (word-by-word slam)

```yaml
- id: word_1
  type: text
  text: "MAKE"
  anchor: center
  position: [360, 360]
  style: {font: "@display", font_size: 150, color: "$ink"}
  animations:
    - {property: opacity, from: 0, to: 1, start: 0.0s, duration: 0.12s}
    - {property: scale,   from: 1.6, to: 1.0, start: 0.0s, duration: 0.28s, easing: ease-out}

- id: word_2
  type: text
  text: "IT"
  anchor: center
  position: [640, 360]
  style: {font: "@display", font_size: 150, color: "$sky"}
  animations:
    - {property: opacity, from: 0, to: 1, start: 0.18s, duration: 0.12s}
    - {property: scale,   from: 1.6, to: 1.0, start: 0.18s, duration: 0.28s, easing: ease-out}

- id: word_3
  type: text
  text: "MOVE"
  anchor: center
  position: [880, 360]
  style: {font: "@display", font_size: 150, color: "$accent"}
  animations:
    - {property: opacity, from: 0, to: 1, start: 0.36s, duration: 0.12s}
    - {property: scale,   from: 1.6, to: 1.0, start: 0.36s, duration: 0.28s, easing: ease-out}
```

For text that must animate as one unit (e.g. move together after appearing),
put words in a `group` and animate the **group**.

---

## 3. Gradient panels, strokes, and dashed outlines

```yaml
- id: card
  type: rounded-rect
  position: [80, 80]
  size: [420, 260]
  corner_radius: 22
  style:
    gradient:
      type: linear
      from: [0, 0]
      to: [420, 260]
      stops:
        - {offset: 0.0, color: "$panel"}
        - {offset: 1.0, color: "#0e1626"}
    stroke: "$sky"
    stroke_width: 2
    dash: [12, 8]

- id: ring
  type: circle
  anchor: center
  position: [1000, 220]
  size: [180, 180]
  style:
    fill: "#00000000"          # transparent fill, stroke only
    stroke: "$accent"
    stroke_width: 6
    cap: round
```

Transparent fill: `#00000000` (alpha 0) or `transparent`.

---

## 4. Striped / checker fills

```yaml
- id: stripes
  type: rect
  position: [80, 380]
  size: [420, 120]
  style:
    pattern:
      type: stripes
      period: 22
      duty: 0.45
      angle: 35
      color_a: "#1c2a44"
      color_b: "#101a2c"
```

`angle` is in degrees; `duty` is the fraction of the period in `color_a`.

---

## 5. SVG icon from a path

```yaml
- id: check
  type: path
  path: "M 4 24 L 18 38 L 44 10"
  position: [120, 500]
  style:
    fill: "#00000000"
    stroke: "#10b981"
    stroke_width: 8
    cap: round
    join: round
```

Open paths with `fill: transparent` render as a clean stroke. Add `Z` to close
if you want a fill.

---

## 6. Morphing shape (path animation)

Shapes with matching subpath counts morph cleanly. Author the animation as SVG
strings:

```yaml
- id: blob
  type: path
  path: "M 60 0 C 100 0 120 30 120 60 C 120 90 100 120 60 120 C 20 120 0 90 0 60 C 0 30 20 0 60 0 Z"
  position: [400, 200]
  size: [120, 120]
  style: {fill: "$sky"}
  animations:
    - property: path
      start: 0s
      duration: 2s
      repeat: infinite
      yoyo: true
      keyframes:
        - {time: 0s, value: "M 60 0 C 100 0 120 30 120 60 C 120 90 100 120 60 120 C 20 120 0 90 0 60 C 0 30 20 0 60 0 Z"}
        - {time: 2s, value: "M 60 10 C 110 20 130 50 110 80 C 90 110 60 110 40 100 C 10 90 0 50 20 25 C 30 12 45 8 60 10 Z"}
```

Keyframed path strings are resampled to a fixed point count, so uneven
control-point counts still interpolate.

---

## 7. Light shafts / god rays (photo plate)

```yaml
compositions:
  - id: main
    effects:
      - {type: vignette, amount: 0.42, radius: 0.9, softness: 0.5}
      - {type: grain, amount: 0.07, seed: 11}
      - {type: chromatic_aberration, amount: 0.0012, angle_degrees: 0}
    layers:
      - id: plate
        objects:
          - id: photo
            type: image
            asset: forest_plate
            anchor: center
            position: [640, 360]
            size: [1600, 1100]
            animations:
              - {property: scale, from: 1.0, to: 1.1, start: 0, duration: 10s, easing: linear}

      - id: rays
        objects:
          - id: ray_a
            type: ellipse
            anchor: center
            position: [420, 210]
            size: [90, 620]
            rotation: -22
            blend_mode: screen
            opacity: 0.32
            style:
              gradient:
                type: linear
                from: [0, 0]
                to: [0, 620]
                stops:
                  - {offset: 0.0, color: "#fff6e2"}
                  - {offset: 0.75, color: "#fff6e2aa"}
                  - {offset: 1.0, color: "#fff6e200"}
            effects:
              - {type: gaussian_blur, radius: 14}
            animations:
              - {property: opacity, from: 0.20, to: 0.42, start: 0, duration: 5s, yoyo: true}
              - {property: x, from: 410, to: 432, start: 0, duration: 9s, yoyo: true}
```

The trick: a thin `ellipse` with a **vertical linear gradient** to transparent,
`blend_mode: screen`, and heavy blur. Repeat 3–5 times with different angles.

---

## 8. Mist / fog band

```yaml
- id: mist_band
  type: rect
  position: [0, 380]
  size: [1280, 220]
  style:
    gradient:
      type: linear
      from: [0, 0]
      to: [0, 220]
      stops:
        - {offset: 0.0, color: "#dfe8e200"}
        - {offset: 0.5, color: "#dfe8e28c"}
        - {offset: 1.0, color: "#dfe8e200"}
  effects:
    - {type: gaussian_blur, radius: 18}
  animations:
    - {property: y, from: 370, to: 396, start: 0, duration: 8s, yoyo: true}
    - {property: scale, from: 1.0, to: 1.06, start: 0, duration: 6s, yoyo: true}
```

---

## 9. Floating motes / dust (many objects)

```yaml
- id: mote_1
  type: ellipse
  anchor: center
  position: [160, 200]
  size: [3, 3]
  opacity: 0.35
  style: {fill: "#f5e9c8"}
  effects:
    - {type: gaussian_blur, radius: 0.6}
  animations:
    - {property: x, from: 152, to: 170, start: 0, duration: 6.5s, yoyo: true}
    - {property: y, from: 196, to: 210, start: 0, duration: 5.2s, yoyo: true}
    - {property: opacity, from: 0.15, to: 0.45, start: 0, duration: 3.4s, yoyo: true}
```

Generate 15–40 with varied start durations (5–9s) and offsets so they never
sync. Distinct durations are what makes the field feel organic.

---

## 10. Falling leaves with rotation

```yaml
- id: leaf_01
  type: path
  path: "M 0 -6 C 2 -5 4 -2 4 2 C 4 5 2 6 0 7 C -2 6 -4 5 -4 2 C -4 -2 -2 -5 0 -6 Z"
  position: [120, -10]
  rotation: -40
  opacity: 0.8
  style: {fill: "#7d6a3f"}
  animations:
    - {property: y, from: -10, to: 730, start: 0.15s, duration: 9.85s, easing: linear}
    - {property: x, from: 120, to: 90, start: 0.15s, duration: 9.85s, easing: linear}
    - {property: rotation, from: -40, to: 320, start: 0.15s, duration: 2.5s, repeat: 4, easing: linear}
```

Stagger each leaf's `start` by ~0.6–1.0 s. Drift `x` in different directions.

---

## 11. Flock of simple birds

```yaml
- id: bird_body
  type: path
  path: "M -20 0 C -18 -3 -12 -5 -6 -4 L -4 -7 L 0 -8 L 4 -7 L 6 -4 C 12 -5 18 -3 20 0 C 18 2 12 3 6 2 L 4 5 L 0 6 L -4 5 L -6 2 C -12 3 -18 2 -20 0 Z"
  position: [-30, 140]
  opacity: 0.92
  style: {fill: "#141c22"}
  animations:
    - {property: x, from: -30, to: 1310, start: 1.5s, duration: 5.85s, easing: linear}
    - {property: y, from: 140, to: 132, start: 1.5s, duration: 5.85s, easing: linear}

- id: bird_wing_l
  type: path
  path: "M 0 0 L -8 -3 L -16 -8 L -24 -6 L -20 -1 L -24 2 L -16 1 L -8 3 Z"
  position: [78, 140]
  rotation: -18
  opacity: 0.92
  style: {fill: "#141c22"}
  animations:
    - {property: x, from: 78, to: 1418, start: 1.5s, duration: 5.85s, easing: linear}
    - {property: y, from: 140, to: 132, start: 1.5s, duration: 5.85s, easing: linear}
    - {property: scale.x, from: 1.0, to: 0.15, start: 0, duration: 0.125s, repeat: infinite, yoyo: true}
```

`scale.x` yoyo at 0.125 s fakes wing flapping. Feathers (wings/body) must move
with identical x/y tracks or they separate.

---

## 12. Sprite sheet playback

```yaml
assets:
  hero_sheet: {type: image, src: "assets/hero.png"}

objects:
  - id: hero
    type: sprite
    asset: hero_sheet
    frame_w: 96
    frame_h: 96
    columns: 6
    position: [200, 400]
    size: [192, 192]
    animation:
      frames: [0, 1, 2, 3, 4, 5]
      fps: 12
      loop: true
```

State machine variant:

```yaml
  - id: hero
    type: sprite
    asset: hero_sheet
    frame_w: 96
    frame_h: 96
    columns: 6
    state: idle
    sprite_states:
      - {name: idle, frames: [0, 1, 2], fps: 6, loop: true}
      - {name: run,  frames: [3, 4, 5], fps: 14, loop: true}
    transitions:
      - {from: idle, to: run, after: 2s}
      - {from: run,  to: idle, after: 4s}
```

`after` is seconds spent in the `from` state. Frame numbers index the sheet
left-to-right, top-to-bottom.

---

## 13. Image sequence

```yaml
assets:
  frames:
    type: image_sequence
    src: "assets/seq/f_%04d.png"
    sequence: {start: 1, count: 120, fps: 24}

objects:
  - id: clip
    type: image
    asset: frames
    position: [0, 0]
    size: [1280, 720]
```

---

## 14. Film: four scenes on one timeline

```yaml
default_timeline: film
compositions:
  - {id: scene_a, duration: 3s, layers: [ ... ]}
  - {id: scene_b, duration: 4s, layers: [ ... ]}
  - {id: scene_c, duration: 3s, layers: [ ... ]}
  - {id: scene_d, duration: 2s, layers: [ ... ]}

timelines:
  - id: film
    duration: 12s
    tracks:
      - id: picture
        clips:
          - {id: a, composition: scene_a, start: 0s,  duration: 3s}
          - {id: b, composition: scene_b, start: 3s,  duration: 4s}
          - {id: c, composition: scene_c, start: 7s,  duration: 3s}
          - {id: d, composition: scene_d, start: 10s, duration: 2s}
```

Author each scene with its own **local** time starting at 0 — the timeline
maps it. A scene that should feel continuous should keep the same subject
position across scenes.

---

## 15. Slow-motion / freeze / reverse / loops (clip time control)

```yaml
clips:
  - {id: slow,    composition: scene_a, start: 0s, duration: 4s, speed: 0.5}
  - {id: frozen,  composition: scene_b, start: 4s, duration: 1.5s, freeze_frame: 1.0s}
  - {id: reverse, composition: scene_c, start: 5.5s, duration: 2s, reverse: true}
  - {id: looping, composition: scene_d, start: 7.5s, duration: 4s, loop_mode: loop}
```

| Control | Effect |
| :-- | :-- |
| `speed: 0.5` | half speed (source advances slower) |
| `speed: 2` | double speed |
| `reverse: true` | source time runs backwards |
| `freeze_frame: 1s` | hold source at 1 s for the whole clip |
| `freeze_ranges` | hold source inside windows |
| `loop_mode: loop` + `loop_count` | repeat source when the clip is longer |
| `time_remap` | non-linear source-time remapping |

---

## 16. Cut to a layer of another composition

```yaml
clips:
  - {id: bg,   composition: scene_a, layer: background, start: 0s,  duration: 6s}
  - {id: hero, composition: scene_a, layer: characters, start: 0.5s, duration: 5s,
     opacity: 0.85}
```

Useful for layering two animated compositions without duplicating objects.

---

## 17. Expression-driven idle motion

```yaml
- id: bob
  type: group
  position: [640, 360]
  animations:
    - {property: y, start: 0, duration: 4s, expression: "360 + 6*sin(time*2.1)"}
  children:
    - {id: body, type: circle, anchor: center, position: [0, 0],
       size: [120, 120], style: {fill: "$sky"}}
```

Expressions need `start`/`duration`; they evaluate against those. Use them for
continuous motion instead of long keyframe lists.

---

## 18. Deterministic "hand-drawn" jitter

```yaml
- id: line
  type: path
  path: "M 0 0 L 400 0 L 400 220 L 0 220 Z"
  position: [80, 200]
  style: {fill: "#00000000", stroke: "$ink", stroke_width: 3}
  animations:
    - {property: rotation, start: 0, duration: 5s,
       expression: "0.35*noise(frame*0.4)"}
```

`noise()` is a deterministic 1-D value noise in `[-1, 1]`, so frames differ but
rerenders are identical.

---

## 19. Physics: bouncing ball on a floor

```yaml
physics:
  gravity: {x: 0, y: 900}
  bodies:
    - {id: ball, body_type: dynamic, shape: {circle: {radius: 18}},
       position: {x: 140, y: 80}, restitution: 0.75, mass: 1,
       color: [255, 200, 60, 255]}
    - {id: floor, body_type: fixed,
       shape: {box: {half_width: 560, half_height: 12}},
       position: {x: 640, y: 640}, color: [70, 70, 84, 255]}
    - {id: wall_l, body_type: fixed,
       shape: {box: {half_width: 12, half_height: 400}},
       position: {x: 70, y: 300}, color: [70, 70, 84, 255]}
```

Bodies are drawn with `color`; they are not `objects`.

---

## 20. Physics: particles, flock, rope, cloth

```yaml
physics:
  emitters:
    - {id: sparks, origin: {x: 400, y: 480}, rate: 40, lifetime: 1.2,
       speed: 180, spread_degrees: 70, size: 3, color: [255, 150, 60, 255],
       gravity: {x: 0, y: 260}, collision_y: 640, restitution: 0.35}
  flocks:
    - {id: birds, count: 18, bounds: [80, 120, 1200, 420], speed: 90,
       neighbor_radius: 70, separation: 1.2, alignment: 1.0, cohesion: 0.8, seed: 5}
  ropes:
    - {id: rope, points: [{x: 900, y: 120}, {x: 950, y: 180}, {x: 1000, y: 240}],
       iterations: 10, stiffness: 0.95}
  cloths:
    - {id: flag, origin: {x: 200, y: 140}, columns: 10, rows: 7, spacing: 14,
       pinned: [[0, 0], [0, 6]]}
```

---

## 21. Component-based card

```yaml
components:
  info_card:
    params:
      title: {type: string, required: true}
      body: {type: string, required: true}
      tint: {default: "$sky"}
    objects:
      - {id: bg, type: rounded-rect, size: [420, 220], corner_radius: 18,
         style: {fill: "$panel", stroke: "{{tint}}", stroke_width: 2}}
      - {id: h, type: text, text: "{{title}}", position: [28, 28],
         style: {font: "@display", font_size: 40, color: "{{tint}}"}}
      - {id: p, type: text, text: "{{body}}", position: [28, 90],
         style: {font: "@display", font_size: 22, color: "$ink"}}

compositions:
  - id: main
    layers:
      - id: cards
        objects:
          - id: card_a
            type: instance
            component: info_card
            position: [100, 120]
            props: {title: "FAST", body: "Rust speed", tint: "#38bdf8"}
          - id: card_b
            type: instance
            component: info_card
            position: [560, 120]
            props: {title: "SAFE", body: "typed IR", tint: "#10b981"}
```

Note: instances do **not** inherit a `font` automatically unless it is set in
component defaults or per object — set it explicitly inside the component.

---

## 22. Voiceover with ducked music

```yaml
assets:
  voice: {type: audio, src: "assets/voice.mp3",
          metadata: {role: voiceover, gain_db: "-2", fade_in: "0.2"}}
  music: {type: audio, src: "assets/music.mp3",
          metadata: {role: music, volume: "0.55", fade_out: "1.5"}}

timelines:
  - id: film
    duration: 20s
    tracks:
      - id: picture
        order: 0
        clips: [ ... ]
      - id: audio
        order: 10
        clips:
          - {id: bgm, asset: music, start: 0s, duration: 20s,
             loop_mode: loop, loop_count: 2}
          - {id: vo, asset: voice, start: 1s, duration: 18s}
```

The audio engine automatically sidechain-ducks `role: music` under
`role: voiceover`. Render writes `final_with_audio.mp4`.

---

## 23. Video footage with colour grade and fades

```yaml
assets:
  clip:
    type: video
    src: "assets/shot.mp4"
    metadata:
      fit: cover
      width: "100%"
      height: "100%"
      video_fade_in: "0.4"
      video_fade_out: "0.6"
      saturation: "0.85"
      contrast: "0.1"

timelines:
  - id: film
    duration: 6s
    tracks:
      - id: main
        clips:
          - {id: shot, asset: clip, start: 0s, duration: 6s, offset: 2s}
```

---

## 24. Camera: whole-scene zoom, pan, roll

MotionScript has a **composition `camera:`** block. It applies a view transform
to the finished composition frame (and to composition clips in timelines), so
every object moves together with no changes to the scene.

### Option A — composition camera (verified)

```yaml
compositions:
  - id: main
    camera:
      zoom: 1.0
      target: [480, 270]        # canvas-space point that stays fixed (default = center)
      position: [0, 0]          # pan offset px: camera right → scene shifts left
      rotation: 0               # roll degrees around target
      animate:
        - {property: camera.zoom, from: 1.0, to: 1.15, start: 0s, duration: 4s, easing: ease-in-out}
        - {property: camera.position.x, from: 0, to: 24, start: 0s, duration: 4s, easing: ease-in-out}
        - {property: camera.rotation.z, from: -1.5, to: 1.5, start: 0s, duration: 4s, yoyo: true, repeat: infinite}
    layers:
      - id: content
        objects:
          - {id: dot, type: circle, position: [480, 270], size: [160, 160],
             style: {fill: "#38bdf8"}}
```

* Zoom > 1 magnifies about `target`; `position` pans (in screen pixels);
  `rotation` rolls around `target`; `fov` is used by the perspective 3D
  camera and ignored in 2D. Add `projection: perspective` for native 3D
  (see §31).
* `animate:` entries use the normal animation DSL (`from/to`, `keyframes`,
  `expression`, `start/delay/duration`, `easing`, `repeat`, `yoyo`, `reverse`).
  Properties: `camera.zoom`, `camera.fov`, `camera.position(.x/.y)`,
  `camera.target(.x/.y)`, `camera.rotation(.z)`.
* An identity camera (zoom 1, no pan/roll) is a no-op; a bad zoom (`<= 0`) is
  `E111`. Pixels outside the source when zooming out/panning fill with the
  composition background.

### Option B — per-object scaling (when a camera is not appropriate)

A zoom of factor `z` about the frame centre `C = (cx, cy)` maps a point `P` to
`C + (P - C) * z`. Animate each object's `position` and `scale` with
expressions (use `anchor: center` so `position` is the visual centre):

```yaml
- id: badge
  type: rect
  anchor: center
  position: [480, 270]
  size: [40, 40]
  style: {fill: "#f00"}
  animations:
    - property: x
      start: 0
      duration: 999s
      expression: "480 + (480-480) * (1 + 0.25*clamp(time/4, 0, 1))"
    - property: scale
      start: 0
      duration: 999s
      expression: "1 + 0.25*clamp(time/4, 0, 1)"
```

A `group`'s `scale` is **not** a camera zoom (it scales child sizes but not
child offsets). Group **position** moves children rigidly, so authoring a wider
scene and panning a group is still a valid pan-only trick.

---

## 25. Measuring a render headlessly

Prefer `motionrust snapshot` for several times in one command (writes PNGs into
`--output`, or `<project>/.motionrust/snapshots` by default):

```bash
./target/release/motionrust snapshot video.yaml --at "0.5s,2s,3.5s" --output /tmp/snaps --json
```

```bash
./target/release/motionrust frame video.yaml --time 3.2s --output /tmp/f.png && \
python3 - <<'PY'
from PIL import Image
import numpy as np
im = np.asarray(Image.open('/tmp/f.png').convert('RGB')).astype(int)
m = im.sum(2) > 60
ys, xs = np.where(m)
print('pixels', m.sum(), 'bbox', (ys.min(), ys.max(), xs.min(), xs.max()) if m.sum() else None)
# dominant colours (rounded)
q = (im[m] // 32 * 32)
uniq, counts = np.unique(q, axis=0, return_counts=True)
for c, n in sorted(zip(uniq.tolist(), counts.tolist()), key=lambda t: -t[1])[:5]:
    print('colour', c, 'px', n)
PY
```

Then check an expected colour appears (e.g. `[56,176,248]`-ish for `#38bdf8`)
in roughly the expected region.

---

## 26. Render just a slice while iterating

`--time` on `frame` lets you sample any moment. For sequences, render into a
scratch dir and delete after looking:

```bash
./target/release/motionrust render video.yaml --timeline film --output /tmp/check --mp4
# review /tmp/check/final.mp4 (or final_with_audio.mp4)
rm -rf /tmp/check
```

`work_area` narrows the emitted range, which is handy for rapidly checking one
transition without re-rendering the whole film.


---

## 27. Project variables + batch variants

Declare defaults once, substitute with `${name}` in any string field, override
from the shell or render every row of a JSON table:

```yaml
schema: motionrust/v1
variables:
  headline: "Roadmap 2027"
  metric: "84%"
  accent: "#f59e0b"
project:
  name: "Deck"
  settings: {width: 960, height: 540, fps: 30, duration: 5s, background: "#0b1020"}
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: headline
            type: text
            text: "${headline}"
            position: [64, 56]
            size: [820, 64]
            style: {font_size: 50, color: "#f8fafc"}
          - id: badge
            type: rounded-rect
            position: [64, 220]
            size: [200, 70]
            corner_radius: 16
            style: {fill: "${accent}"}
            animations:
              - property: scale.x
                start: 0s
                duration: 999s
                expression: "ease_out(clamp(time/0.6, 0, 1)) * 0.84"
```

```bash
motionrust frame  deck.yaml --time 1.5s --var headline="Launch day" --var accent="#38bdf8"
motionrust snapshot deck.yaml --var metric=100% --at 1.5s --json
```

`rows.json`:

```json
[
  {"name": "roadmap", "headline": "Roadmap 2027", "accent": "#f59e0b"},
  {"name": "hiring",  "headline": "We are hiring", "accent": "#38bdf8"}
]
```

```bash
# PNG frame sequences into renders/<name>/
motionrust render deck.yaml --batch rows.json --output renders/{name}
# one MP4 per row (requires the video feature)
motionrust render deck.yaml --batch rows.json --mp4 --output "renders/{name}.mp4"
```

Notes: `${name}` also works inside `expression:` strings (e.g. `* ${budget}/100`);
`$${name}` escapes to a literal `${name}`; unknown placeholders are `E110`.
Values are substituted as strings, so quote colors/text in YAML. Row keys win
over `--var`. See `motionrust docs variables` for a full walkthrough.

---

## 28. Scripting expressions (`let`, `fn`, `if`, deterministic noise)

```yaml
- id: chip
  type: rounded-rect
  position: [64, 300]
  size: [240, 60]
  corner_radius: 12
  style: {fill: "#38bdf8"}
  animations:
    - property: opacity
      start: 0s
      duration: 999s
      expression: |
        fn bump(x) = ease_out(clamp(x, 0, 1));
        let start = 0.4;
        let delay = 0.1 * hash(3);          # deterministic 0..1 per id
        if (time < start + delay) { 0 } else { bump((time - start - delay) / 0.5) }
    - property: y
      start: 0s
      duration: 999s
      expression: |
        let base = 300;
        base + 24 * (1 - ease_out(clamp((time - 0.5) / 0.6, 0, 1)))
    - property: rotation
      start: 0s
      duration: 999s
      expression: "2.5 * sin(time * 1.7 + hash2(1, 2) * 6.28)"
```

`let` bindings are block-scoped; `fn` definitions sit at the top of the script
(recursion bounded); `if cond { a } else { b }` and `cond ? a : b` work.
Deterministic randomness: `hash(x)` / `hash2(x, y)` in `[0,1)`, `noise(x)` /
`noise2(x, y)` / `fbm(x, octaves)` in `[-1,1]`. Extra helpers: `remap(x,a,b,c,d)`,
`wrap(x,lo,hi)`, `pingpong(x,len)`, `step(edge,x)`, `smoothstep(a,b,x)`,
`ease_in/out/in_out(x)`, `clamp01(x)`, `sign`, `fract`, `hypot`, `dist`,
`atan2`, `log/log10/log2`, `deg/rad`. Keep everything a pure function of
`time` so renders stay deterministic.

---

## 29. Built-in blocks (catalog → add → include → instance)

```bash
motionrust catalog --tag caption --json          # inspect ids, params, usage
motionrust add lower-third --output blocks/lower-third.yaml
```

```yaml
includes:
  - path: "blocks/lower-third.yaml"
  - path: "blocks/caption-pill.yaml"
project:
  name: "With blocks"
  settings:
    width: 960
    height: 540
    fps: 30
    duration: 4s
    background: "#0b1020"
    defaults:
      font: "@font"                 # REQUIRED for text blocks to render
assets:
  font: {type: font, src: "assets/DejaVuSans-Bold.ttf"}
compositions:
  - id: main
    layers:
      - id: overlays
        objects:
          - id: ident
            type: instance
            component: lower_third
            position: [64, 400]
            props: {name: "Maya Chen", role: "Motion Designer", accent: "#38bdf8", start: 0.4}
          - id: cap
            type: instance
            component: caption_pill
            position: [480, 430]   # caption pill is centered on [0, 0]
            props: {text: "Blocks assemble fast", start: 1.2, seconds: 1.8, accent: "#22d3ee"}
```

Available blocks: `title-card`, `lower-third`, `stat-card`, `caption-pill`,
`progress-bar`, `quote-card`, `cta-pill`, `chapter-card`, `glow-orb` (all in
`blocks/` and embedded in the binary). Timing props such as
`start` / `seconds` work because component `{{param}}` substitution reaches
animation `expression:` strings and tween values. Blocks are authored for
960×540+; smaller canvases produce `lint` overflow warnings.

---

## 30. One-pass review: check, lint, snapshot, render

Plan the scene first and write the complete file in one pass; then verify
once. Do **not** loop snapshot → tweak → snapshot — renders cost time and
tokens, while `check`/`lint` are cheap.

```bash
# 1. compile gate
motionrust check video.yaml
# 2. static audits: missing assets, static scenes, overflow, safe area, contrast, overlaps
motionrust lint video.yaml --json
# 3. ONE snapshot command at early/middle/late times
motionrust snapshot video.yaml --at "0.4s,1.6s,3.1s" --output /tmp/snaps --json
# 4. new/edited animation timings only (optional): keyframe times
motionrust keyframes video.yaml
# 5. optional live viewer: scrubber, play/pause (Space), frame step (←/→)
motionrust preview video.yaml --port 4173     # blocks; open http://127.0.0.1:4173/
# 6. final render
motionrust render video.yaml --output out --mp4
```

* `preview` compiles once at startup — restart it after editing files. It
  serves `/meta` and `/frame?t=1.5&composition=main&format=jpg|png&scale=0.75`
  from the same deterministic renderer.
* `snapshot`/`preview` hit the same render path as `render`; in debug builds
  blur/grain/chromatic-aberration on large canvases can be 50–100× slower than
  release — use a release build for full renders and effect-heavy scenes.
* `lint` is advisory (warnings) except missing assets / missing clip
  compositions; pass `--strict` to fail on warnings in CI.
* `motionrust docs <topic>` works offline inside the binary; `doctor` checks
  the `video` feature and FFmpeg/FFprobe availability.

---

## 31. Native 3D scene (mesh + procedural material + light + 3D camera)

Use `camera.projection: perspective` and `type: mesh` / `type: light` objects.
The 3D pass renders behind 2D text overlays; 3D transforms/animations accept
`position.x/y/z`, `rotation.x/y/z`, `scale.x/y/z`.

```yaml
schema: motionrust/v1
validation: strict
project:
  name: "3D orb"
  settings: {width: 960, height: 540, fps: 30, duration: 4s, background: "#01020a"}
compositions:
  - id: main
    duration: 4s
    camera:
      projection: perspective
      fov: 42
      position: [0, 80, 320]
      target: [0, 0, 0]
      sky: stars
      bloom: 0.8
      bloom_threshold: 0.78
      exposure: 1.05
      animate:
        - {property: camera.position.x, expression: "280 * cos(0.18 * time)", start: 0s, duration: 4s}
        - {property: camera.position.z, expression: "280 * sin(0.18 * time)", start: 0s, duration: 4s}
    layers:
      - id: scene
        objects:
          - {id: ambient, type: light, light: {kind: ambient, color: "#5a74b8", intensity: 0.2}}
          - {id: key, type: light, position: [0, 60, 60],
             light: {kind: point, color: "#fff0d2", intensity: 2.4, range: 0}}
          - id: sun
            type: mesh
            mesh: {primitive: sphere, radius: 18, segments: 32, rings: 16,
                   material: {pattern: sun, emissive_strength: 1.6}}
          - id: earth
            type: mesh
            mesh:
              primitive: sphere
              radius: 10
              segments: 48
              rings: 24
              material:
                pattern: earth
                color: "#0d3f8f"
                color2: "#2f8a4a"
                color3: "#f2f8ff"
                atmosphere: "#57a8ff"
                atmosphere_strength: 1.0
                roughness: 0.48
                specular: 0.45
            animations:
              - {property: position.x, expression: "70 * cos(0.7 * time)", start: 0s, duration: 4s}
              - {property: position.z, expression: "70 * sin(0.7 * time)", start: 0s, duration: 4s}
              - {property: rotation.y, expression: "35 * time", start: 0s, duration: 4s}
```

Check/render:

```bash
motionrust check scene3d.yaml
motionrust frame scene3d.yaml --composition main --time 2s --output orb.png
motionrust render scene3d.yaml --composition main --output out3d --mp4 --codec h264
```

Verify conventions: `motionrust docs 3d`; full solar-system source:
`examples/3d-solar-system/video.yaml`. Invalid camera values are `E112`;
invalid/missing mesh or light blocks are `E113`.
