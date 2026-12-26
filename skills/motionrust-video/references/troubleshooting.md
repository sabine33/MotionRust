# MotionRust troubleshooting

Diagnostics carry a location chain:

```
error[E002]: unknown property 'bogus' (at video.yaml -> composition[main] -> layer[l] -> object[r] -> bogus)
  hint: ...
```

Read it right-to-left: object → layer → composition → file → property. That is
the exact key to fix.

`check` exits non-zero on errors. Per **permissive** mode most unknown-key /
missing-file issues become warnings (`warning[E002]: ...`).

---

## 1. Diagnostic codes and what actually causes them

| Code | Meaning | Typical fix |
| :-- | :-- | :-- |
| `E001` | unsupported `schema:` | use `schema: motionrust/v1` (the only supported schema) |
| `E002` | unknown property | typo, or field at the wrong nesting level (see §2) |
| `E003` | empty `project.name` | give it a name |
| `E004` | canvas width/height 0 | set both > 0 |
| `E005` | bad fps/timebase | positive fps; timebase `"30"`, `"30000/1001"`, `"ntsc"` |
| `E006` | bad duration | `6s`, `500ms`, `90f`; non-negative |
| `E007`–`E009` | colour config / colour string / `$token` | check `#rrggbb`, `rgba()`, palette key |
| `E010` | no compositions | add at least one |
| `E011` | duplicate composition id | rename |
| `E012` | `default_composition` not found | match an id |
| `E013` | external composition file unreadable | path relative to project file |
| `E014` | external composition parse error | fix YAML syntax |
| `E015` | composition id mismatch | `composition.id` must equal the project declaration |
| `E020` | asset file missing | path wrong, or file not there |
| `E021` | duplicate asset id | rename |
| `E022` | invalid asset kind | `image font video audio data image_sequence auto` |
| `E023` | unknown asset reference | declare it under `assets:` |
| `E030` | unknown component | declare under `components:` |
| `E031` | component instantiation cycle | break the recursion |
| `E032` | missing required component prop | pass it in `props:` |
| `E033` | unknown prop passed (strict) | remove or declare a param |
| `E040` | duplicate layer id | rename |
| `E041` | duplicate object id in a composition | ids are global to the composition, even across layers |
| `E042` | `parent` references an unknown id | parents must exist in the same layer |
| `E043` | parent/child cycle | remove the loop |
| `E044` | bad `blend_mode` | one of the 14 names |
| `E050` | unknown object `type` | see the type table |
| `E051` | negative `size` | sizes ≥ 0 |
| `E052` | `image` without `asset`/`src` | add one |
| `E053` | `text` without `text`/`spans` | add content |
| `E054` | negative animation timing | `start`/`duration` ≥ 0 |
| `E055` | opacity out of range | `0..1` or `0%..100%` |
| `E060`–`E070` | timeline/track/clip/marker/event id and reference errors | duplicates, bad timebase, unknown clip source, cyclic timeline |
| `E071` | invalid `characters:` schema | check rig fields |
| `E072` | invalid `physics:` schema | check body shape/joint kinds |
| `E080` | invalid SVG path data / unreadable SVG document | fix path syntax |
| `E081` | bad gradient/pattern | ≥2 stops, valid spread/type |
| `E082` | unknown font family | add it to `fonts:` or use `style.font` with a path |
| `E083` | bad/missing shape geometry | `path` needs `path` data; sprite needs frame size |
| `E084` | unknown shape modifier | only `trim_path` |
| `E085` | bad morph/fill-rule | matching subpath counts/closed flags |
| `E086` | bad style/text/pattern option | cap/join/spread/align/letter_spacing/line_height |
| `E087` | duplicate font face (family, weight, style) | remove one |
| `E088` | unsupported SVG element skipped | remove `text/image/use` etc. from the SVG |
| `E089` | bad trim range | `0 ≤ start ≤ end ≤ 1` |
| `E090` | invalid effect | missing **required** field, unknown field, bad `animate` times |
| `E093` | `audio_react.src` missing | fix the path |
| `E100` | include declares an unsupported schema | set `schema: motionrust/v1` or remove it |
| `E101` | warning: include redefines an id | rename in one of the files |
| `E110` | variable error: unknown `${name}` placeholder, non-scalar variable, or non-mapping/list `variables:` | declare under top-level `variables:`, pass `--var name=value`, or escape with `$${name}` |
| `E111` | invalid camera: `zoom <= 0` or non-camera property in `camera.animate` | `zoom` > 0; animate only `camera.zoom/fov/position/target/rotation` |
| `E112` | invalid 3D camera setting (`projection`, `fov`, `near`, `far`, `sky`, `bloom`, `exposure`) | `projection: 2d|perspective`; `fov` 1..179; positive `near`/`far`; `sky: none|stars|space` |
| `E113` | invalid or missing 3D `mesh:` / `light:` block | use a supported primitive or inline `vertices`+`faces`; give `type: mesh`/`type: light` a matching block |
| `E114` | unknown `easing` | use a listed easing name |
| `E115` | unknown animation property | fix the name, or prefix `custom.` if intentional |
| `E116` | unknown animation `preset` | use a listed preset |
| `E117` | expression cannot run (syntax, unknown variable or function) | fix the expression |
| `W001` | unknown `validation:` value | `strict` or `permissive` |
| `W089` | both `text` and `spans` | spans win; remove `text` |

> Include gotcha (verified): an include's asset `src` resolves from the **main
> project's** directory, not the include file's folder. If your includes sit in
> `scenes/`, write `src: "scenes/art/plate.jpg"`, otherwise you get
> `E020` listing `project/art/plate.jpg`.

---

## 2. `E002 unknown property` — the expensive one

Causes, in order of frequency:

1. **Wrong nesting.** Text styling belongs in `style:`:
   ```yaml
   # ✗ E002: unknown property 'font'
   - {id: t, type: text, text: "hi", font: "@f"}
   # ✓
   - {id: t, type: text, text: "hi", style: {font: "@f"}}
   ```
2. **Typo.** `positon`, `duraton`, `animations` vs `animation`, `blendmode`
   vs `blend_mode`.
3. **A field that doesn't exist.** `shadow:`, `filter:`, `rotate:` and
   `translate:` are not MotionScript fields. Use `effects:`, `rotation`,
   `position`.
4. **Layer-only fields inside an object** (`locked`) or object fields on a
   timeline clip.
5. `text_reveal`, `text_path`, `spans`, `fill_rule`, `clip_path`, `modifiers`,
   `vertices`, `frame_w/h`, `columns`, `animation`, `sprite_states`, `state`,
   `transitions` are all **top-level object fields**, not inside `style`.

During a large edit, run with `--permissive` to see all problems at once as
warnings, fix them, then go back to strict.

---

## 3. Blank / empty frame

Checklist, fastest first:

1. **Text has no font.** A `text` object without `style.font` or
   `style.font_family` is skipped, and stderr says
   `warning: text object '<id>' has no style.font; skipping text`.
2. **`visible: false`** on the object, or a parent, or the layer.
3. **Layer `opacity: 0`** or object `opacity: 0`.
4. **Off-canvas.** With the default `anchor: top-left`, a `position` near the
   bottom-right plus a big `size` can put everything outside.
5. **Wrong time.** The animation may have finished (to `opacity: 0`) or not
   started. Render the middle.
6. **Clip window.** With a timeline, the clip's `start`/`duration` may not
   cover your `--time`.
7. **`--composition` vs `--timeline`.** Rendering a composition that is only
   ever used as a clip target is fine, but rendering a *timeline* id with
   `--composition` (or vice versa) selects the wrong thing or errors.
8. **Image asset unresolved.** `motionrust assets video.yaml` marks
   `(MISSING)`. Check that the asset path is relative to the main project
   file (or project root for `includes:`) and that the file exists. Bundled
   examples are self-contained and commit their placeholder media.
9. **Font file not found:** the text path exists but is unreadable — check
   `@asset` id vs the file path.

Quick probe:

```bash
./target/release/motionrust info video.yaml
./target/release/motionrust assets video.yaml
./target/release/motionrust frame video.yaml --time 2s --output /tmp/probe.png
```

---

## 4. Object in the wrong place

* `position` refers to the **anchor**, which defaults to `top-left`. If you
  expected the position to be the centre, add `anchor: center`.
* Children of a group are **local** to the parent: `position: [10, 10]` is 10 px
  from the group's origin, scaled by the group's `scale`.
* A child animating `x` moves in local space; the parent's world offset still
  applies.
* `rotation` is around `pivot`, which defaults to the anchor. To spin a shape
  around its centre with `anchor: top-left`, add `pivot: center`.
* `%` lengths resolve against the **parent** size, not the canvas, when nested.
* `vertices` with percent units resolve against the parent reference box — use
  pixels for artwork.

---

## 5. `E090 invalid effects`

* **Every parameter is required.** The message names the missing field.
* Colour params are `[r, g, b, a]` arrays — a hex string is a type error.
* `animate:` only accepts the scalar params listed for that effect, with
  strictly increasing `time`.

Minimal valid effects (each of these passes `check`):

```yaml
- {type: gaussian_blur, radius: 2}
- {type: motion_blur, angle_degrees: 0, distance: 6, samples: 8}
- {type: drop_shadow, dx: 3, dy: 4, blur: 6, color: [0,0,0,180], opacity: 0.7}
- {type: inner_shadow, dx: 1, dy: 1, blur: 3, color: [0,0,0,120], opacity: 0.5}
- {type: glow, radius: 6, color: [120,200,255,200], intensity: 0.8}
- {type: hue_saturation, hue_degrees: 10, saturation: 1.1, brightness: 0.0}
- {type: exposure, stops: 0.2}
- {type: contrast, amount: 1.1, pivot: 0.5}
- {type: vignette, amount: 0.35, radius: 0.5, softness: 0.45}
- {type: grain, amount: 0.025, seed: 42}
- {type: pixelate, block_size: 6}
- {type: wave_distortion, amplitude: 4, wavelength: 40, phase: 0, horizontal: true}
- {type: chromatic_aberration, amount: 1.2, angle_degrees: 0}
- {type: displacement_map, amount: 3, seed: 9}
- {type: rim_light, angle_degrees: -140, width: 16, color: [255,246,232,255], intensity: 0.85}
- {type: soft_shadow, dx: 8, dy: 14, blur: 18, color: [40,60,90,200], opacity: 0.55}
- {type: directional_fade, angle_degrees: 90, span: 0.45, color: [20,16,28,160]}
```

---

## 6. `--mp4` fails

```
--mp4 requires the `video` feature: build with the default features (`cargo build --release`) or `--features video`
```
→ rebuild with default features (which enable `--features video`).

```
video dimensions must be positive and even, got 1281x719
```
→ set even `width`/`height` in `settings` (4:2:0 requirement).

```
FFmpeg was not found; install FFmpeg to mux audio
```
→ only when the timeline has audio; install FFmpeg/ffprobe or drop audio.

Output naming: a silent timeline writes `final.mp4`. With audio you also get
`audio_mix.wav` and **`final_with_audio.mp4`**.

---

## 7. `includes:` fails on a JSON project

```
Error: parsing video.json
Caused by: expected value at line 1 column 1
```

The include resolver serialises the merged document as YAML and then re-parses
them as JSON when the project is `.json`. Current limitation: **a JSON project
cannot use `includes:`**. Workarounds:

1. keep the project YAML (includes may themselves be YAML or JSON), or
2. inline everything into one JSON document.

JSON projects without `includes:` are fully supported, including inline
compositions with effects, blend modes, characters and physics.

Related: external composition `file:` targets are always YAML, even from a JSON
project.

---

## 8. Animations that "don't work"

* **Easing name not recognised** → `E114` (older engines: silently `linear`). Only these exist:
  `linear ease-in ease-out ease-in-out ease-in-cubic ease-out-cubic
  ease-in-out-cubic smoothstep cubic-bezier(...) step(...) step-start
  step-end discrete hold constant hermite catmull-rom spring
  damped-oscillation`. There is **no** `elastic-out`, `bounce-out`,
  `back-out`, `expo`, `circ`.
* **Property that isn't animatable**: `clip_path`, `corner_radius`, `dash`,
  `blend_mode`, `visible`, `text`, per-object effect params.
* **`from`/`to` with the wrong value type**: animating `color` needs colour
  strings; animating `position` needs 2-element arrays (or animate `x`/`y`).
* **Keyframe times not ordered / outside the intended span.** They are sorted,
  but the playback window is `start` + `duration`; times outside it are
  clamped.
* **`repeat: infinite` + `yoyo`** is a loop; without `yoyo` it restarts.
* **Child animating `x` in world numbers** when it should be local. Children
  animate local; add the parent offset yourself.
* **Expression returning non-finite** (unknown variable) → falls back to
  keyframe/base value, so the object looks static.

---

## 9. Text looks wrong

| Symptom | Cause |
| :-- | :-- |
| nothing drawn | no font (see §3) |
| wrong font | `style.font_family` resolves only if the family is in `fonts:` |
| overlapping lines | `line_height` too small for the size; default 1.2 |
| no wrapping | `wrap: true` **and** a `max_width` or a `size` width |
| alignment does nothing | no `size`: the box is exactly the text width |
| text runs off the canvas | no `size` + long string; set a box and `wrap` |
| missing glyphs (e.g. Nepali, CJK) | the font lacks the glyphs — supply a font that has them |
| reveal shows nothing at t=0 | reveal starts at `start`; use a later frame |
| text on path truncated | the path is shorter than the text; lengthen it |

---

## 10. Images / sprites

* A `sprite` **requires** `frame_w` and `frame_h` (positive) and either
  `animation` or `sprite_states`.
* If `columns` is omitted it is derived from the sheet width and `frame_w`.
* Sprite playback is driven by the object's **source time** (composition time
  or clip-mapped time); in a timeline with `speed`/`offset` it follows those.
* An `image` without `size` draws at native pixel size — huge source images
  will overflow the canvas.
* GIFs animate automatically by source time.

---

## 11. Performance

The renderer is CPU-only, 2×2 supersampled.

Cheapest wins, in order:

1. **Smaller canvas.** 480×320 renders roughly an order of magnitude faster
   than 1080p. Design small, upscale the numbers at the end if needed.
2. **Fewer heavy blurs.** Large `gaussian_blur` radii and per-object blur on
   many objects dominate render time.
3. **Fewer objects** where a gradient suffices (e.g. a radial gradient instead
   of a blurred ellipse for a glow).
4. **Lower fps** for drafts (12–15 fps is enough to judge motion).
5. **Shorten duration** while iterating; extend at the end.
6. Physics: fewer particles/flock members, fewer substeps.

Practical loop: 480×320 @ 15 fps @ 3 s for design → final size/fps/duration for
export.

**Build profile matters enormously for effects.** Debug builds of the engine
can be 50–100× slower on `gaussian_blur`, `grain`, `chromatic_aberration` and
large canvases (a single 960×540 debug snapshot with those effects took ~4.5
minutes vs ~1 second in release). Use a release binary for `snapshot`,
`preview` and `render` whenever effects/1080p are involved.
To check many moments cheaply use `motionrust snapshot --at ...` (one process,
compiled once) instead of repeated `frame` invocations.

---

## 12. Verifying an output is real

```bash
ls -la out/
python3 - <<'PY'
import os
for name in ('final.mp4', 'final_with_audio.mp4'):
    p = os.path.join('out', name)
    if os.path.exists(p):
        d = open(p, 'rb').read()
        print(name, len(d), 'bytes', 'moov' if b'moov' in d else 'NO MOOV')
PY
```

A valid MP4 is tens of KB or more and contains `moov`. A few hundred bytes
means frames were not encoded.

Frames: `out/frame_000000.png` … count should equal
`ceil(duration * fps)` (composition) or the `work_area` frame span (timeline).

Also run `motionrust lint video.yaml` (missing assets, static scenes, overflow,
title-safe, contrast, clip overlap) and `motionrust snapshot video.yaml --at 0,<middle>,<end> --json`
to confirm frames are non-blank before the full render. `motionrust doctor
[PROJECT]` checks the binary's `video` feature, FFmpeg/FFprobe and compilation.

---

## 13. Schema baseline

MotionScript has one supported schema: `schema: motionrust/v1`. Older schema
headers and legacy composition-level top-level `objects:` are rejected
(`E001` / `E002`); place every object inside a named layer under `layers:`.


---

## 14. `lint` findings (audit, not compile diagnostics)

`motionrust lint PROJECT [--composition ID | --timeline ID] [--json] [--strict]`

| Code | Severity | Cause / fix |
| :-- | :-- | :-- |
| `missing_asset` | error | local asset path does not exist — fix `src:` or add the file |
| `missing_clip_composition` | error | timeline clip names a composition that does not exist |
| `sweep_static` | warning | composition ≥ 3s has no animation, camera track, effects, physics, characters or audio react — add motion or shorten |
| `empty_scene` | warning | no visible drawable objects |
| `object_offscreen` | warning | object's box is completely outside the canvas |
| `text_overflow` | warning | text object's declared box overflows the canvas (box-based, not glyph bounds) |
| `text_outside_safe_area` | warning | text box extends outside the 80% title-safe box |
| `low_contrast` | warning | text-only scene text below WCAG 4.5:1 (3.0:1 for ≥32px) against the composition background |
| `clip_overlap` | warning | two clips overlap on one timeline track |
| `zero_length_clip` / `zero_duration_timeline` | warning | empty clip/timeline |

Notes:

* Layout checks skip rotated objects and groups; contrast only runs when every
  visible drawable is text (so the background is the true backdrop).
* Text boxes are checked from the authored `size`, not measured glyphs — large
  fixed-size text boxes on small canvases (or blocks designed for 960×540+)
  can produce `text_overflow` warnings while looking fine; shrink the box or
  treat as intentional.
* Exit code is non-zero on errors; `--strict` fails on warnings too.

---

## 15. Variables & batch pitfalls

* **YAML quoting.** `${name}` lives inside strings, so quote the whole value:
  `text: "${headline}"`, `color: "#38bdf8"` via `"${accent}"`. Do not write
  `variables: {a: "${b}"}` expecting chained defaults — defaults are read before
  substitution and are not substituted themselves.
* **Literal `${...}` in text.** Use `$${name}` to emit `${name}` unchanged.
* **Variable in a number field.** Substitution is textual on string scalars;
  put `${n}` inside an `expression:` string (`"${budget}"`), or in a quoted
  `from:`/`to:` value, not in a numeric field like `size: ["${w}", 10]`.
* **Unknown variable** → `E110` listing the missing names. Add it under
  `variables:` or pass `--var`.
* **List form** `variables: [{id, default, type}]` is supported; a non-scalar
  default or list item without `id`/`name` is `E110`.
* **Batch rows.** `--batch rows.json` accepts a JSON array of objects or
  `{"rows":[...]}`. Keys starting with `_` are ignored as variables; non-scalar
  values are JSON-stringified. `name`/`id` (or the 1-based index) names output.
  `--output` with `{...}` is a per-row template (`renders/{name}.mp4`), an
  existing/extensionless path is treated as a directory; unknown template keys
  error before rendering. Row keys override `--var`.
* **Resolved values** are printed by `motionrust info`.

---

## 16. Camera gotchas

* `camera:` belongs to a composition (or external composition file). It is not
  available on component instances.
* Defaults: `zoom: 1`, `target: [width/2, height/2]`, `position: [0,0]`,
  `rotation: 0`, `fov: 45`. Identity camera = no resampling (exact pixels).
* **Pan direction:** `position: [dx, dy]` moves the camera; the scene shifts
  the opposite way (`dx > 0` → content appears to slide left).
* `zoom` must be > 0 (`E111` otherwise). `zoom > 1` magnifies about `target`;
  pixels outside the source after zoom-out/pan are filled with the composition
  background (transparent inside timeline clip targets).
* `camera.animate` accepts the standard animation entries; only camera
  properties are allowed (`camera.zoom`, `camera.fov`, `camera.position(.x/.y)`,
  `camera.target(.x/.y)`, `camera.rotation(.z)`). A typo'd property is `E111`.
* For timeline clips of compositions, the camera is evaluated at the clip's
  source time, before the composition effect stack.
* If you need per-element motion rather than a lens, use `expression:` on
  positions/scales (cookbook §24 Option B); a group's `scale` is still not a
  camera.
* **3D scenes** use `camera.projection: perspective` plus `type: mesh` /
  `type: light` objects. 3D objects render in the native pass behind 2D
  overlays (they are not depth-tested against 2D objects); `mesh`/`light`
  blocks on other object types are `E113`. `fov` is ignored by the 2D camera.
  See `motionrust docs 3d` and cookbook §31.

---

## 17. Blocks, preview, snapshot & keyframes notes

* **Text blocks render blank** → the project has no default font. Declare a
  font asset and set `project.settings.defaults.font: "@font"` (or set
  `style.font` per object). This is the #1 reason a block "does nothing".
* **`add` path** → defaults to `blocks/<id>.yaml` relative to the current
  working directory; `--output DIR` writes `<DIR>/<id>.yaml`. In `includes:`
  paths are resolved relative to the project file (unlike asset `src` paths
  inside includes, which are main-project-relative).
* **Block timing props don't work** if you put `{{start}}` into a typed field
  like `start:` on an animation — component substitution reaches
  `expression:`, tween `from`/`to` and keyframe values, not animation `start` /
  `duration` fields. Use expression-driven timing (see the shipped blocks) or
  place the instance in a timeline clip that starts when you need it.
* **Preview port busy** → pass `--port <other>`; it binds `--host` (default
  127.0.0.1). The project is compiled once at startup; restart after edits.
  `/frame` errors return HTTP 500 with the message as text; use
  `format=png` or `scale=0.5` for smaller/faster frames.
* **Snapshot times** are clamped to `[0, duration - 1/fps]`. `--at` accepts
  comma-separated time strings (`0,1.5s,500ms,90f`); `--range A,B --samples N`
  samples evenly (N=1 → midpoint). Default snapshot dir is
  `<project>/.motionrust/snapshots`.
* **`keyframes` shows 0s and 999s** for old expression-only tracks? Tracks with
  an expression and a synthetic far-future endpoint (>100s) are skipped; real
  keyframes report `delay + keyframe time` for the first cycle.

