# HyperFrames Parity Benchmark (M0)

This directory turns **"MotionRust is equivalent to HyperFrames"** into a
repeatable, pass/fail suite. Each entry is a representative video category
people actually build with HyperFrames (launch films, explainers, captions over
footage, data stories, vertical social clips, decks with template variables,
grade/effects, kinetic type, reusable component libraries) plus explicit
**gap prototypes** for capabilities MotionRust does not have yet.

## Run it

```bash
./parity/run.sh             # build (debug or cached) + check + snapshots + blank detection
./parity/run.sh --quick     # compile checks only
./parity/run.sh --release   # build release first (recommended for the full matrix)
python3 parity/harness.py --only 01-launch-film,06-deck-slide
```

Outputs:

* `parity/report.json` — machine-readable report (status per entry, snapshot stats, timings).
* `parity/out/<id>/snapshot_*.png` — review frames (safe to delete/regenerate).
* `parity/parity.json` — the manifest. `expected: pass` entries must compile and
  render non-blank snapshots; `expected: gap` entries must fail to compile until
  the missing capability lands (then move the entry to `pass`).
* The Rust integration test `tests/parity_tests.rs` runs compile checks for every
  entry and renders a fast subset inside `cargo test`.

## Status matrix

Tracks the capability domains in the HyperFrames parity roadmap (M0–M5).

| # | Category | HyperFrames reference | Expected | Status |
| :-- | :-- | :-- | :-- | :-- |
| 01 | launch / promo film | `types/launch.md` | pass | benchmarks 3-scene timeline + title/stat/CTA blocks |
| 02 | explainer / tutorial | `types/explainer.md` | pass | camera pan/zoom, text reveal, `let`/`fn` scripting, blocks |
| 03 | captions / overlays | `captions.md`, `overlays.md` | pass | timed caption pills + lower-third ident |
| 04 | data / charts | `types/data.md` | pass | hand-built bars, count-up cross-fade, stat callout |
| 05 | vertical / social 9:16 | `types/vertical.md` | pass | 360×640 kinetic text + caption bar + progress |
| 06 | slide deck + variables | slideshow skill, `format.md` | pass | `${variables}` + `rows.json` batch rows + camera drift |
| 07 | grade / grain / glow | media-treatment, `types/3d.md` | pass | vignette, grain, animated blur, chromatic aberration, glow, screen blend |
| 08 | kinetic typography | `motion.md` | pass | staggered slide/wobble/underline with scripted helpers |
| 09 | component / block library | hyperframes-registry | pass | all 9 `blocks/*.yaml` via includes + instances |
| 10 | 3D / simulation hero | `types/3d.md` | **gap** | needs Phase 11 3D engine (mesh/glTF, PBR, lights, camera) |
| 11 | Lottie / After Effects | `runtimes.md` | **gap** | needs a Lottie/dotLottie runtime |
| 12 | real-place map overlay | `film.md` | **gap** | needs a map/geodata node on baked imagery |

## Tooling already in place (M1)

* **Variables + batch render**: `${name}` substitution, `--var k=v`,
  `render --batch rows.json` (`06-deck-slide/rows.json` exercises it).
* **Scripting**: `let`/blocks, `if/else`, user `fn` with recursion,
  deterministic `hash`/`noise2`/`fbm`, extended math (`ease_in/out`, `remap`, …).
* **Camera**: composition `camera:` (zoom/target/position/rotation/fov) with
  object-style `animate:` tracks; applied to compositions and timeline clips.
* **QA loop**: `snapshot`, `keyframes`, `lint` (layout/contrast/static/assets/
  timeline), `preview` server, `docs`, `doctor`.
* **Block library**: `catalog`, `add`, and `blocks/*.yaml` (9 components).

## Extending the corpus

1. Add `projects/<id>/video.yaml` (+ rows/assets as needed).
2. Add an entry to `parity/parity.json` with `selection`, `snapshot_times`,
   `expected` and a short `notes` line.
3. Run `./parity/run.sh --only <id>` and inspect `parity/out/<id>/*.png`.

Fonts for the corpus live in `parity/assets/` (DejaVu Sans Bold, see
`DEJAVU-FONT-LICENSE.txt`); projects reference them relatively so the corpus is
self-contained.
