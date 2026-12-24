# MotionScript Full-Schema Sample

`examples/full-schema/video.yaml` is a single, runnable MotionScript project
that intentionally demonstrates the **entire `motionrust/v2` schema** — meant
to be read by humans and LLMs as the canonical worked example of the language.
An identical copy is kept at `docs/full-schema-example.yaml` and in the
`motionrust-video` skill as `references/full-schema-example.yaml`.

## Run it

```bash
# from the MotionRust-Engine repo root
./target/release/motionrust check    examples/full-schema/video.yaml
./target/release/motionrust info     examples/full-schema/video.yaml
./target/release/motionrust snapshot examples/full-schema/video.yaml --at 1.2s --output /tmp/snaps
./target/release/motionrust snapshot examples/full-schema/video.yaml --timeline master --at 7.6s --output /tmp/snaps-master
./target/release/motionrust lint     examples/full-schema/video.yaml
```

`check` passes under `validation: strict`; `lint` reports 0 errors and only
advisory layout/title-safe warnings (the gallery compositions pack many demos
onto one 640×360 canvas on purpose).

## What it covers

| Area | Where in the file |
| :-- | :-- |
| Variables (`${name}`), mapping form, `--var`/batch | top-level `variables:` + `showcase` text/accent/script |
| Project metadata, settings, color config, palette, defaults | `project:` |
| Includes (with variables in included file) + built-in block include | `includes:` + `scenes/shared.yaml`, `../../blocks/lower-third.yaml` |
| Assets: image, shorthand path, svg-as-image, **image_sequence**, **video**, **audio**, **data**, font | `assets:` |
| Font registry (`asset:` and `src:` faces) | `fonts:` |
| Components (params, defaults, objects; project + composition-local) + instances | `components:`, `override_scene.components`, `stat_chip`, `kicker_tag` |
| Characters: bones, IK, clips, states/transitions (at + trigger), skinned mesh with texture+deform, sprite atlas, expressions, visemes, lip-sync, controller/input/jump, follow, look_at, blend | `characters:` |
| Physics: all body types/shapes, joints, springs, emitters, flocks, ropes, cloths, paths, noise fields | `physics:` |
| Composition: overrides (width/height/fps/timebase/color/defaults/local assets/fonts/components), legacy top-level `objects`, external composition `file:`, embedded `timeline:`, camera + animate, audio_react, effects+animate | `compositions:` |
| All object types: rect, rounded-rect, circle, ellipse, line, polygon (sides + vertices), star, path (morph/clip/fill_rule/modifiers), svg (asset + src), text (spans, reveal, text_path), image (asset/src/alias), sprite (flat + state machine), group/children, parent ref, null, instance | `shapes_gallery`, `text_gallery`, `media_gallery` |
| Styles: solid, linear/radial gradients with spreads, checker/stripes patterns, legacy stroke + dashes/caps/joins, multi-pass strokes incl. gradient stroke, all text style options | `shapes_gallery`, `text_gallery` |
| Animations: tween, keyframes, expression scripts (`let`/`fn`/`if`/`hash`/`noise2`), presets (all 11), repeat/yoyo/reverse, composition replace/add/multiply, easing variants, all animatable property aliases | `shapes_gallery` (`anim_bundle`, `alias_radius_panel`), `showcase` |
| Effects: all 17 types (composition-level and per-object) + animated effect parameter | `showcase.effects`, `effects_gallery`, per-object stacks |
| Media metadata for video and audio assets | `assets.clip.metadata`, `assets.voice.metadata` |
| Timelines: markers (range/color/metadata), events, track options, all clip sources (composition, composition+layer, nested timeline, color, video asset, audio asset), all timing controls (start/end/duration, offset, in/out point, trim, speed, reverse, loop_mode/count, freeze_frame/ranges, time_remap) | `timelines:` (`interlude`, `master`) |

## Placeholder media (`assets/`, `scenes/`)

All files are tiny generated placeholders committed so the project is
self-contained:

* `assets/DejaVuSans-Bold.ttf` + license (font)
* `assets/plate.png`, `assets/sheet.png` (sprite sheet 4×2), `assets/lips.png` (mesh texture), `assets/seq/frame_0001..0004.png` (image sequence)
* `assets/badge.svg`, `assets/data.json`
* `assets/clip.mp4` (2s 320×180 H.264), `assets/voice.wav` (2s 330 Hz sine)
* `scenes/shared.yaml` (included component using a main-project variable), `scenes/external_scene.yaml` (external composition file)
