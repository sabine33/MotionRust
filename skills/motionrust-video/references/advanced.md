# MotionRust advanced reference

Characters, physics, media, components at scale, JSON/multi-file projects,
project variables/batch rendering, the composition camera, the QA/preview/block
tooling (M1) and the MotionRust capability benchmark (M0), plus how rendering is
actually scheduled.

> Full worked example of every section: `references/full-schema-example.yaml`
> (`examples/full-schema/video.yaml` with assets).

---

## 1. Components at scale

Components are macro expansion, not objects: instances become a `group` root
with namespaced children (`<instance_id>::<child_id>`).

```yaml
components:
  stat:
    params:
      value: {type: number, required: true}
      label: {type: string, required: true}
      tint: {default: "$sky"}
    defaults: {font_size: 22}
    objects:
      - {id: card, type: rounded-rect, size: [220, 130], corner_radius: 14,
         style: {fill: "$panel", stroke: "{{tint}}", stroke_width: 2}}
      - {id: num, type: text, text: "{{value}}", position: [20, 18],
         style: {font: "@display", font_size: 56, color: "{{tint}}"}}
      - {id: cap, type: text, text: "{{label}}", position: [20, 86],
         style: {font: "@display", color: "$ink"}}

# usage
- id: kpi_a
  type: instance
  component: stat
  position: [80, 120]
  props: {value: 42, label: "fps", tint: "#38bdf8"}
```

Rules and limits:

* Props are **strings after substitution**. `{{value}}` with `42` becomes
  `"42"`. That's fine for `text`, but not for numeric fields (`size`,
  `position`) — compute those in the template or pass a full string.
* Substitution covers colours, fonts, text, paths and asset ids, including
  stroke pass colours (`style.strokes[].color`), **and animation
  `expression:` strings, tween `from`/`to` values and keyframe values**. The
  legacy single `style.stroke` is **not** substituted — using
  `stroke: "{{tint}}"` fails `E009`; write `strokes: [{color: "{{tint}}",
  width: 2}]`. Numeric/typed geometry fields (`size`, `position`, animation
  `start`/`duration`) are not substituted.
* Because expressions are substituted, blocks can be parameterised by timing:
  `expression: "clamp((time - {{start}})/0.15, 0, 1) * clamp(({{start}} + {{seconds}} - time)/0.2, 0, 1)"`.
  This is how the built-in blocks in `blocks/*.yaml` expose `start`, `seconds`,
  `value`, etc. `motionrust catalog --json` shows each block's parameters and
  YAML; `motionrust add <id>` writes one for `includes:`. Text blocks need a
  project font via `project.settings.defaults.font: "@font"`.
* `defaults:` on a component/branch apply to the expansion.
* Unknown prop → `E033` (strict). Missing required → `E032`.
* Recurse only through different components; self-recursion is `E031`.

Scaling pattern: to make a whole card reusable at multiple sizes, either
parameterise the geometry strings (`{{w}}px`) — strings are legal in `size` —
or instantiate the component inside a `group` and scale the group.

---

## 2. Character rigs

### 2.1 Bones and poses

```yaml
characters:
  rigs:
    - id: biped
      debug_bones: true
      bones:
        - {id: root,  position: {x: 0, y: 0}}
        - {id: torso, parent: root,  length: 90}
        - {id: neck,  parent: torso, length: 24}
        - {id: head,  parent: neck,  length: 40}
        - {id: arm_l, parent: torso, length: 55, position: {x: -22, y: 10}}
        - {id: fore_l, parent: arm_l, length: 50}
```

* `position` is relative to the parent's **tip**.
* `length` is used by IK and by debug drawing, not by FK.
* `rotation`, `scale` are local.

Evaluate a pose from a clip:

```yaml
      clips:
        - id: wave
          duration: 1.2
          looped: true
          tracks:
            - bone: arm_l
              keyframes:
                - {time: 0.0, rotation: 0}
                - {time: 0.4, rotation: -70}
                - {time: 0.8, rotation: -20}
                - {time: 1.2, rotation: 0}
```

Bone `position` can also be keyed (`position: {x,y}` per keyframe).

### 2.2 IK / constraints

```yaml
      ik:
        - {id: reach, root: arm_l, mid: fore_l, end: fore_l,
           target: {x: 120, y: 60}, enabled: true}
```

Per-instance override:

```yaml
      ik_targets:
        reach: {x: 160, y: 20}
```

```yaml
      follow: {target: {x: 700, y: 300}, stiffness: 2.0}   # spring toward a point
      look_at: {target: {x: 200, y: 100}, bone: head}      # rotate a bone to a point
```

### 2.3 State machines

```yaml
      states:
        - id: idle
          clip: idle
          transitions:
            - {to: wave, at: 2.0, duration: 0.25}     # after 2 s in this state
            - {to: walk, trigger: "start_walk", duration: 0.15}
```

`at` is **seconds since entering the state**; `duration` is the crossfade.
Triggers fire from initial prompts (`trigger:` on the instance).

Blend two poses explicitly with `blend_from` / `blend_to` / `blend` (0..1).

### 2.4 Skinned meshes

```yaml
      meshes:
        - id: torso
          color: [232, 196, 160, 255]
          layer: 10
          vertices:
            - {position: {x: -34, y: 0},  weights: [{bone: torso, weight: 1}]}
            - {position: {x: 34, y: 0},   weights: [{bone: torso, weight: 1}]}
            - {position: {x: 40, y: 90},  weights: [{bone: torso, weight: 0.7},
                                                  {bone: neck,  weight: 0.3}]}
            - {position: {x: -40, y: 90}, weights: [{bone: torso, weight: 0.7},
                                                  {bone: neck,  weight: 0.3}]}
          triangles: [[0, 1, 2], [0, 2, 3]]
```

* `weights` blend bone transforms; weights are normalised.
* `layer` orders meshes within the rig (lower first).
* `texture:` + per-vertex `uv:` maps real art onto the mesh.
* `deform:` is driven by expression/viseme channels:

```yaml
          deform:
            - {channel: mouth_open, offsets: [[2, 0, 26], [3, 0, 26]]}
```

### 2.5 Face channels and lip-sync

```yaml
      expressions:
        happy:  {mouth_open: 0.25, mouth_wide: 0.4}
        sad:    {mouth_open: 0.05, mouth_wide: -0.2}
      visemes:
        A: {mouth_open: 1.0, mouth_wide: 0.1}
        O: {mouth_open: 0.7, mouth_round: 0.8}
```

Automatic lip-sync (needs FFmpeg):

```yaml
  characters:
    - id: speaker
      rig: biped
      position: {x: 360, y: 320}
      lip_sync:
        src: "voice.wav"        # project-relative
        fps: 30
        duration_seconds: 0     # 0 = whole file
        offset_seconds: 0.15    # align with the audio track
        gain: 1.1
```

Analysed channels: `mouth_open`, `mouth_wide`, `mouth_round`, `energy`. They
override authored expression values for those keys and are also available to
expressions when the composition sets `audio_react:`.

### 2.6 Sprite rigs

```yaml
      sprite:
        src: "art/atlas.png"
        frame_width: 64
        frame_height: 64
        columns: 4
        animations:
          idle: {frames: [0, 1], fps: 4, looped: true}
          walk: {frames: [4, 5, 6, 7], fps: 10, looped: true}

  characters:
    - {id: hero, rig: biped, position: {x: 200, y: 500}, sprite_animation: walk}
```

### 2.7 Controllers

For deterministic movement without physics:

```yaml
      controller:
        move_speed: 120
        acceleration: 400
        gravity: 1400
        jump_speed: 380
        ground_y: 600
      input:
        horizontal: 1
        jump: false
      jump_at: 1.2
```

---

## 3. Physics

One project-level scene. It simulates in composition time starting at `t=0`.

```yaml
physics:
  fixed_dt: 0.016666667
  substeps: 2
  gravity: {x: 0, y: 900}
  wind: {x: 10, y: 0}
  turbulence: 6
  seed: 99
  checkpoint_interval: 30
  bodies: []      # Rapier rigid bodies
  joints: []      # fixed | revolute | prismatic
  springs: []
  emitters: []    # particles
  flocks: []      # boids
  ropes: []       # Verlet
  cloths: []      # Verlet grid
  paths: []       # Catmull-Rom keyed paths
```

### Limits and constraints

* `fixed_dt` ∈ `(0, 0.1]`; `substeps` 1..32.
* Bounds: 2000 bodies, 64 emitters, 32 flocks, 64 ropes, 16 cloths, 256
  paths, 32 noise fields.
* `shape:` must contain exactly one key: `{box: {half_width, half_height}}` or
  `{circle: {radius}}`.
* `mass > 0`; body ids unique.
* Simulation caps at 10 million fixed steps.

### Bodies

```yaml
  bodies:
    - id: floor
      body_type: fixed
      shape: {box: {half_width: 600, half_height: 10}}
      position: {x: 640, y: 660}
      color: [60, 64, 78, 255]
    - id: crate
      body_type: dynamic
      shape: {box: {half_width: 30, half_height: 30}}
      position: {x: 500, y: 420}
      mass: 2
      restitution: 0.15
      friction: 0.8
      color: [200, 160, 90, 255]
```

`body_type`: `dynamic | fixed | kinematic`. `force` / `impulse` add a constant
kick, `velocity` sets the initial speed. `color` is what gets drawn (there is
no mesh body).

### Joints, springs

```yaml
  joints:
    - {a: root_anchor, b: arm, kind: revolute, anchor_a: {x: 0, y: 0}, anchor_b: {x: 0, y: 0}}
    - {a: base, b: slider, kind: prismatic}
    - {a: a, b: b, kind: fixed}
  springs:
    - {a: crate, b: hook, stiffness: 40, damping: 4, rest_length: 60}
```

### Particles

```yaml
  emitters:
    - id: smoke
      origin: {x: 640, y: 600}
      rate: 30               # per second
      burst: 0               # initial particle count
      lifetime: 2.5
      speed: 60
      spread_degrees: 40
      angle_degrees: -90     # base direction (up)
      size: 8
      color: [200, 200, 210, 140]
      gravity: {x: 0, y: -20}
      wind: {x: 12, y: 0}
      turbulence: 4
      collision_y: 700       # bounce plane
      restitution: 0.2
```

### Flocking

```yaml
  flocks:
    - {id: starlings, count: 24, bounds: [100, 100, 1180, 460], speed: 110,
       neighbor_radius: 80, separation: 1.4, alignment: 1.0, cohesion: 0.9, seed: 7}
```

`seed` makes flock/mote placement deterministic.

### Ropes, cloth, paths

```yaml
  ropes:
    - {id: vine, points: [{x: 900, y: 80}, {x: 930, y: 140}, {x: 960, y: 200}],
       iterations: 8, stiffness: 0.96}
  cloths:
    - {id: banner, origin: {x: 300, y: 120}, columns: 8, rows: 6,
       spacing: 14, iterations: 8, pinned: [[0, 0], [0, 6]]}
  paths:
    - id: camera_path
      closed: false
      points:
        - {time: 0, position: {x: 200, y: 500}}
        - {time: 3, position: {x: 900, y: 320}}
        - {time: 6, position: {x: 1400, y: 420}}
```

---

## 4. Media: video and audio

### 4.1 Video clips

Assets carry all playback metadata as strings:

```yaml
assets:
  shot:
    type: video
    src: "assets/shot.mp4"
    metadata:
      fit: cover
      x: "0"
      y: "0"
      width: "100%"
      height: "100%"
      rotation_degrees: "0"
      opacity: "1"
      video_fade_in: "0.3"
      video_fade_out: "0.3"
      brightness: "0.05"
      contrast: "0.1"
      saturation: "0.9"
      hue_degrees: "0"
      audio: "false"
```

`fit`: `contain | cover | fill | none`. Width/height accept `px` or `%`.
Rotation is around the frame centre. `audio: "true"` lets the embedded audio
join the mix.

Place on a timeline:

```yaml
tracks:
  - id: footage
    clips:
      - {id: a, asset: shot, start: 0s, duration: 5s, offset: 1.2s}
```

`offset` is the source in-point, `speed`/`reverse` remap source time, and
overlapping clips auto-crossfade.

### 4.2 Audio clips

```yaml
assets:
  vo:
    type: audio
    src: "assets/voice.mp3"
    metadata:
      role: voiceover
      gain_db: "-2"
      pan: "0"
      fade_in: "0.15"
      fade_out: "0.4"
      pitch_semitones: "0"
      highpass_hz: "80"
      lowpass_hz: "15000"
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

`role`: `voiceover` (aliases `voice`) | `music` | `sfx` | `other`.
Voiceover automatically sidechain-ducks `music` tracks.

Volume automation:

```yaml
metadata:
  volume_keyframes: '[{"time":0,"value":0},{"time":0.3,"value":1},{"time":8,"value":1},{"time":9,"value":0}]'
```

The value is a **time → gain** curve applied per frame.

### 4.3 Outputs

| Situation | Files |
| :-- | :-- |
| composition render, no audio | `frame_*.png`, `final.mp4` |
| timeline render, no audio | `frame_*.png`, `final.mp4` |
| timeline with audio | `frame_*.png`, `final.mp4`, `audio_mix.wav`, `final_with_audio.mp4` |

`audio_mix.wav` is 48 kHz stereo PCM by default. FFmpeg/ffprobe are required
for decode and mux; the AV1 video is encoded in-process.

### 4.4 Audio-reactivity for graphics

```yaml
compositions:
  - id: reactive
    audio_react:
      src: "assets/voice.wav"
      fps: 30
      gain: 1.2
      offset: 0s
```

```yaml
          - id: bars
            type: rect
            anchor: bottom-center
            position: [640, 640]
            size: [400, 40]
            style: {fill: "$sky"}
            animations:
              - property: scale.y
                start: 0
                duration: 999s
                expression: "0.2 + 2.0 * audio.energy"
              - property: height
                start: 0
                duration: 999s
                expression: "40 + 120 * audio.energy"
```

Use a long `duration` so the expression stays "live" for the whole scene.

---

## 5. JSON projects

The complete file is a JSON object with the same keys. Things to watch:

* Units are strings where YAML allowed bare tokens: `"3s"`, `"40px"`, `"50%"`.
  Numbers work for the plain pixel/second forms.
* Nested maps must be real objects; there are no YAML anchors.
* Inline compositions may carry `effects`, `width/height/fps`, `layers`,
  `objects`, `timeline`, `audio_react`, `assets`, `fonts`, `components`.
* External composition `file:` targets are YAML.
* `includes:` is broken for JSON projects — inline instead.

```json
{
  "schema": "motionrust/v2",
  "validation": "strict",
  "default_composition": "intro",
  "default_timeline": "film",
  "project": {
    "name": "JSON Film",
    "settings": {
      "width": 1280, "height": 720, "fps": 30, "duration": "8s",
      "background": "#0a0f18",
      "color": {"palette": {"sky": "#38bdf8", "ink": "#f8fafc"}}
    }
  },
  "assets": {
    "display": {"type": "font", "src": "assets/DejaVuSans-Bold.ttf", "preload": true}
  },
  "fonts": [{"family": "DejaVu Sans", "weight": 700, "asset": "display"}],
  "compositions": [
    {
      "id": "intro", "duration": "3s",
      "effects": [{"type": "vignette", "amount": 0.3, "radius": 0.5, "softness": 0.4}],
      "layers": [{"id": "l", "objects": [
        {"id": "t", "type": "text", "text": "JSON", "position": [80, 300],
         "style": {"font": "@display", "font_size": 120, "color": "$ink"},
         "animations": [{"property": "opacity", "from": 0, "to": 1,
                         "start": "0s", "duration": "0.8s", "easing": "ease-out"}]}
      ]}]
    }
  ],
  "timelines": [
    {"id": "film", "duration": "3s", "tracks": [
      {"id": "picture", "clips": [
        {"id": "c1", "composition": "intro", "start": "0s", "duration": "3s"}
      ]}
    ]}
  ]
}
```

Validate and render it exactly as YAML:

```bash
./target/release/motionrust check film.json
./target/release/motionrust render film.json --timeline film --output out --mp4
```

---

## 6. Multi-file projects

```yaml
# video.yaml
schema: motionrust/v2
project:
  name: "Big Film"
  settings: {width: 1920, height: 1080, fps: 30, duration: 30s}
includes:
  - path: "scenes/assets.yaml"
  - path: "scenes/characters.yaml"
  - path: "scenes/scene_a.yaml"
  - path: "scenes/scene_b.yaml"
compositions:
  - id: main
    layers: [ ... ]        # main project's own scene
timelines:
  - id: film
    tracks:
      - {id: picture, clips: [
          {id: a, composition: scene_a, start: 0s, duration: 15s},
          {id: b, composition: scene_b, start: 15s, duration: 15s}
        ]}
```

```yaml
# scenes/assets.yaml — shared media
schema: motionrust/v2
project: {name: "shared media"}       # ignored except as a label
assets:
  # include paths resolve from the MAIN project's directory
  plate: {type: image, src: "scenes/art/plate.jpg", preload: true}
  vo:    {type: audio, src: "scenes/audio/vo.wav"}
```

```yaml
# scenes/scene_a.yaml — a composition with local assets
schema: motionrust/v2
project: {name: "scene A"}
assets:
  local_font: {type: font, src: "scenes/fonts/Display.ttf"}
compositions:
  - id: scene_a
    duration: 15s
    layers:
      - id: l
        objects:
          - {id: bg, type: image, asset: plate, position: [0, 0], size: [1920, 1080]}
```

Rules:

* Only `assets`, `fonts`, `components`, `compositions`, `timelines` merge.
* The project declaring the composition wins id collisions in maps (`E101`
  warning).
* `src` paths in an include resolve against the **main project's** directory,
  not the include's folder (verified). Write them from the project root.
* Up to 8 resolution passes. v1 includes are rejected (`E100`).
* `check` reports the merged asset count:
  `OK: Big Film (3 compositions, 1 timelines, 6 assets)`.

---

## 7. Render scheduling and determinism

Per-timeline output:

1. For each frame index in `work_area`:
   * evaluate the timeline to a scene state (expressions use the deterministic
     scripting evaluator; `${var}` placeholders were already substituted at
     compile time),
   * composite track by track (isolated targets when a track/clip/object has
     opacity < 1, a non-normal blend mode, or effects),
   * decode media clips as needed (FFmpeg, LRU cached),
   * apply the source composition's camera view transform (zoom about target,
     pan, roll; skipped when identity) at the clip's source time,
   * apply composition effects,
   * draw characters,
   * step and draw physics,
   * push the RGBA frame into the encoder or save a PNG.
   For a standalone composition the pipeline is the same minus tracks; the
   camera view is applied after the scene is drawn (before returning the
   frame).
2. Flush the encoder → `final.mp4`.
3. Mix audio → `audio_mix.wav` (if any audio clips).
4. Mux → `final_with_audio.mp4` (FFmpeg).

Determinism guarantees:

* No wall-clock, no RNG without a seed.
* `grain.seed`, `displacement_map.seed`, flock/emitter `seed`, physics `seed`
  make noise repeatable.
* Expression `noise()` is a hash of position — stable across runs.
* Scripting randomness is deterministic: `hash(x)`, `hash2(x, y)`, `rand(seed)`
  in `[0,1)`; `noise2(x, y)`, `fbm(x, octaves)` in `[-1,1]`. User functions have
  a bounded call depth (64) and step budget so runaway recursion fails cleanly
  and falls back to keyframes.
* Media decoding is timestamp-based and deterministic for CFR sources; VFR
  sources use timestamp seeks.

Caching:

* Decoded images/media are LRU-cached within a run.
* Physics keeps a bounded checkpoint cache per composition, so `frame --time
  10s` simulates forward deterministically.
* The renderer holds one frame in flight when encoding MP4 (flat memory).

---

## 8. Diagnostics for advanced features

| Area | Codes |
| :-- | :-- |
| characters | `E071` invalid character library/schema |
| physics | `E072` invalid physics scene/schema |
| media | runtime `anyhow` errors from FFmpeg (missing binary, bad stream, unsupported filter) |
| audio_react | `E093` missing source |
| includes | `E100` v1 include, `E101` id clash |
| variables | `E110` unknown placeholder / invalid variables declaration |
| camera | `E111` non-positive zoom / non-camera property in `camera.animate` |
| effects | `E090` |

Audit findings are separate from compile diagnostics — run `motionrust lint
PROJECT [--json] [--strict]` (codes: `missing_asset`, `missing_clip_composition`,
`sweep_static`, `empty_scene`, `object_offscreen`, `text_overflow`,
`text_outside_safe_area`, `low_contrast`, `clip_overlap`, `zero_length_clip`,
`zero_duration_timeline`; see `motionrust docs lint`).

A `check` passes even if FFmpeg is missing; the failure appears at render time
when media is actually decoded. If you plan to use audio or video assets,
verify `ffmpeg`/`ffprobe` on PATH *before* the final render.


---

## 9. Project variables & batch rendering (M1)

Compilation pipeline with variables:

1. Parse the main document, resolve `includes:` (merge assets/fonts/components/
   compositions/timelines) as before.
2. Extract top-level `variables:` (mapping `name: scalar` or list
   `[{id|name, default|value, type?}]`), merge `--var name=value` overrides
   (list key is `id`/`name`; mapping keys are names). Values stringify numbers
   and booleans; non-scalars are `E110`.
3. Remove the `variables:` section and recursively substitute `${name}` inside
   every string scalar of the merged document (including included content and
   `expression:` strings). `$${name}` escapes to literal `${name}`; unknown
   names are collected into one `E110` error.
4. Parse/validate/compile as usual; the resolved map is stored in
   `CompiledProject.variables` for `info`, tooling and batch output naming.
5. Fast path: when no variables are declared, no `${` appears and no
   overrides are passed, the original text is used unchanged (no YAML
   round-trip).

Batch rendering (`render --batch rows.json`):

* Rows = JSON array of objects, or `{"rows": [...]}`. Keys starting with `_` are
  reserved/ignored; scalar values become variables; `name`/`id` also names the
  output (fallback: 1-based zero-padded index, e.g. `001`).
* Each row compiles the project again with base `--var` values merged with the
  row (row wins), then renders through the same variant function as a single
  render.
* Output resolution: `--output` with `{...}` is interpolated per row (`{name}`,
  `{id}`, `{index}` or any variable key; unknown key errors); a directory-like
  output gets `<name>.mp4` / `<name>/`; no output → `<project>/output/batch/`.
  MP4 outputs write the video (and `audio_mix.wav` + `<stem>_with_audio.mp4`
  beside it when audio exists).

---

## 10. Composition camera internals (2D)

`compositions[].camera` compiles to `CompiledCamera { base: CameraState, tracks }`:

* Base fields: `zoom` (>0, default 1), `target`/`center` (`[x,y]` or `[x,y,z]`,
  default `[width/2, height/2, 0]`), `position` (`[x,y]` pan px, default
  `[0,0,0]`), `rotation` (roll degrees around target, sets `rotation_deg[2]`),
  `fov` (clamped 1..179, stored for 3D support; unused in 2D).
* `animate:` entries compile into ordinary `AnimationTrack`s using
  `PropertyId::Camera*` (`camera.zoom`, `camera.fov`, `camera.position(.x/.y/.z)`,
  `camera.target(.x/.y/.z)`, `camera.rotation(.x/.y/.z)`), evaluated through
  `AnimationEngine::evaluate_tracks_with_audio` with the base `CameraState`.
  Invalid properties or non-positive zoom are `E111`.
* Forward view mapping: `screen = target + R(rotation) * ((world - target - position) * zoom)`.
  Application uses inverse mapping with bilinear sampling:
  `world = target + position + R(-rotation) * ((screen - target) / zoom)`.
  Samples landing outside the frame take the fill colour (composition
  background for standalone frames, transparent for timeline clip targets).
  Identity cameras (`zoom=1`, no pan/roll) skip resampling entirely.
* Where applied: `render_composition_image` applies the camera after objects,
  characters and physics are drawn (so it transforms the whole scene), before
  returning the image. In timelines, each clip whose source is a composition
  applies that composition's camera to the clip target before the composition
  effect stack and compositing — evaluated at the clip's
  `time_map.source_time_seconds`.
* The camera is a composition-level block; component instances cannot declare
  one.

---

## 11. Tooling, blocks & benchmark benchmark (M0/M1)

* **`lint`** (`src/audit.rs`): besides compile diagnostics, audits missing local
  assets (errors), referenced compositions, static scenes (≥3s with no object
  animations, camera tracks, effects, physics, characters or audio react),
  empty scenes, objects fully off-canvas, text box overflow, 80% title-safe
  text, WCAG contrast for text-only scenes (4.5:1 normal, 3.0:1 for ≥32px), and
  clip overlaps/zero-length clips. Layout checks skip rotated objects and
  groups; boxes use authored `size` rather than measured glyph bounds.
* **`snapshot`**: resolves times from `--at` (comma-separated time strings),
  `--range START,END [--samples N]`, or 5 default samples (0, 25%, 50%, 75%,
  last frame), clamps to `[0, duration - 1/fps]`, renders through the normal
  composition/timeline image path and writes
  `<output>/snapshot_<label>_<idx>_t<secs>.<png|jpg>` (default output
  `<project>/.motionrust/snapshots`). `--json` prints the paths.
* **`keyframes`**: per-composition object animation tracks (including camera
  tracks) with absolute first-cycle times `delay + keyframe time`; tracks with
  an expression and a synthetic far-future endpoint (>100s) are skipped.
  `--render` snapshots all unique keyframe times.
* **`preview`** (`src/preview.rs`): compiles once, spawns a render worker
  thread (own `AssetCache`/`MediaCache`, requests via channel) and a minimal
  non-blocking `std::net::TcpListener` HTTP loop. Routes: `/` (self-contained
  HTML viewer with scrubber, play/pause, frame step, view selector, keyboard
  shortcuts), `/meta` (JSON canvas/fps/duration/compositions/timelines/
  variables), `/frame?t=&composition=&timeline=&format=jpg|png&scale=`
  (renders on demand and encodes JPEG q86 or PNG). Default `127.0.0.1:4173`;
  safe to test with port 0 (`PreviewServer.addr`, `stop()`).
* **`blocks`** (`src/blocks.rs`, `blocks/*.yaml`): embedded block registry with
  `catalog` (filter by `--query`/`--tag`, `--json` includes YAML and usage
  snippet) and `add` (writes `blocks/<id>.yaml` or `--output`). Blocks are
  ordinary include-ready documents containing a component; instantiate with
  `type: instance, component: <name>, props: {...}`. Shipped: `title-card`,
  `lower-third`, `stat-card`, `caption-pill`, `progress-bar`, `quote-card`,
  `cta-pill`, `chapter-card`, `glow-orb`.
* **`docs`** (`src/docs.rs`): embedded topics `schema`, `guide`, `migration`,
  `expressions`, `variables`, `camera`, `lint`, `preview`, `blocks`, `benchmark`.
* **`doctor`**: reports version, `video` feature status, `ffmpeg`/`ffprobe` on
  PATH, and (when given a project) whether it compiles; exits 0 (JSON
  `{"ok": bool, "checks": [{status,name,detail}]}`).
* **Benchmark benchmark** (`benchmark/`): `benchmark.json` manifest of 12 entries
  (9 `expected: pass` categories + 3 `expected: gap` prototypes: 3D hero,
  Lottie, map film), projects under `benchmark/projects/`, `harness.py`/`run.sh`
  driving `check` + `snapshot` + blank detection via PIL/numpy, writing
  `benchmark/report.json` and `benchmark/out/<id>/`. `tests/benchmark_tests.rs` verifies
  compile for all pass entries, that gap entries still fail, and renders a fast
  subset. Use `./benchmark/run.sh --release` for the full matrix (debug builds are
  very slow on the grade/effects project). When a gap feature lands, move the
  entry to `expected: pass`.
