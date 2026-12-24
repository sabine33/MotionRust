//! Built-in documentation topics for `motionrust docs [TOPIC]`.

const SCHEMA_DOC: &str = include_str!("../docs/schema.md");
const GUIDE_DOC: &str = include_str!("../docs/motionscript-guide.md");
const MIGRATION_DOC: &str = include_str!("../docs/migration.md");

const VARIABLES_DOC: &str = r##"# Project variables & batch render

Declare defaults at the top level of a project; override them from the CLI
(`--var name=value`) or from rows in a batch file (`render --batch rows.json`).

```yaml
schema: motionrust/v2
variables:
  headline: "Hello, world"
  accent: "#38bdf8"
  budget: 42
project:
  name: "Variables demo"
  settings: {width: 1280, height: 720, fps: 30, duration: 4s}
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: title
            type: text
            text: "${headline}"
            position: [80, 120]
            size: [1000, 90]
            style: {font_size: 64, color: "${accent}"}
          - id: bar
            type: rect
            position: [80, 260]
            size: [400, 24]
            style: {fill: "${accent}"}
            animations:
              - property: scale.x
                start: 0s
                duration: 1.2s
                expression: "clamp(time/1.2, 0, 1) * ${budget}/100"
```

* `${name}` placeholders are substituted inside every string scalar after
  `includes:` are merged and before YAML is parsed — so they work in `text:`,
  colors, asset paths, animation `expression:` strings and `from:`/`to:` values.
* Declared values may be string, number or boolean; list form is also accepted:
  `variables: [{id: headline, default: "Hello"}]`.
* `$${name}` escapes a placeholder and emits the literal text `${name}`.
* Unknown placeholders are compile errors (`E110`).
* `motionrust info` prints resolved variables; `motionrust frame/render/snapshot/
  lint/preview` accept `--var key=value` (repeatable).

## Batch rendering

```bash
motionrust render project.yaml --batch rows.json --mp4 --output "renders/{name}.mp4"
```

`rows.json` is a JSON array of objects (or `{"rows": [...]}`). Each row's keys
become variables for that render; `name`/`id` (or the 1-based index) names the
output. Output may be a `{key}` path template or a directory; without `--output`
files go to `<project>/output/batch/<name>.mp4` (or `<name>/` for PNG frames).
"##;

const EXPRESSIONS_DOC: &str = r##"# Expressions & scripting

Animatable properties accept `expression:` strings evaluated deterministically
every frame. The context provides `time`, `t` (local/cycled time), `duration`,
`progress` (0..1), `fps`, `frame`, `iteration`, `value` (keyframe value at this
time), audio channels (`audio.energy`, `mouth_open`, …) and constants
`pi`, `tau`, `e`.

## Scripting

```yaml
expression: |
  let speed = 2.0;
  let wobble = sin(time * speed) * 12;
  fn bump(x) = ease_out(clamp(x, 0, 1));
  200 + wobble * bump(time / 1.5)
```

* `let name = value;` — local bindings inside `{ ... }` blocks; blocks are
  scoped and evaluate to their last expression (`if cond { a } else { b }`).
* `fn name(a, b) = expr;` — user-defined functions (top of the script);
  recursion is allowed up to a 64-call depth and a step budget.
* `if cond { ... } else { ... }`, `if (cond) a else b`, `if ... else if ...`,
  and the classic `cond ? a : b` ternary.
* Operators: `+ - * / % ^`, comparisons (`== != < <= > >=`), `&& || !`.
* Numbers include scientific notation (`1e-3`).

## Built-in functions

`sin cos tan asin acos atan atan2 abs sign floor ceil round trunc fract sqrt
hypot dist exp exp2 log log10 log2 deg rad min max pow clamp clamp01 lerp
remap step smoothstep ease_in ease_out ease_in_out mod wrap pingpong
noise noise2 fbm hash hash2 rand random`

* `hash(x)` / `hash2(x, y)` / `rand(seed)` — deterministic PRNG in `[0, 1)`.
* `noise(x)` (1D) / `noise2(x, y)` / `fbm(x, octaves)` — value noise in `[-1, 1]`.
* `remap(x, in_min, in_max, out_min, out_max)`, `wrap(x, lo, hi)`,
  `pingpong(x, length)`, `step(edge, x)`.
* Keep expressions pure functions of `time` — never wall-clock time or
  unseeded randomness — so every render frame is reproducible.

Examples are also embedded in `docs/motionscript-guide.md` (`motionrust docs
guide`)."##;

const CAMERA_DOC: &str = r##"# Composition camera (2D)

Add a `camera:` block to a composition. It applies a post-scene view transform
(zoom about `target`, pan, roll) to the rendered composition frame and to
composition clips inside timelines.

```yaml
compositions:
  - id: main
    camera:
      zoom: 1.1
      target: [640, 360]     # canvas point kept fixed (alias: center)
      position: [0, 0]       # pan offset in px (camera right -> scene left)
      rotation: 0            # roll in degrees around target
      fov: 45
      animate:
        - {property: camera.zoom, from: 1.0, to: 1.35, start: 0s, duration: 4s, easing: ease-in-out}
        - {property: camera.position.x, from: 0, to: 120, start: 0s, duration: 16s, expression: "60 * sin(time)"}
        - {property: camera.rotation.z, from: -2, to: 2, start: 1s, duration: 3s, yoyo: true, repeat: infinite}
```

* Base keys: `zoom` (>0), `target` / `center` (`[x, y]` or `[x, y, z]`),
  `position` (`[x, y]` pan offset in pixels), `rotation` (roll degrees), `fov`.
* `animate:` uses the same animation entries as objects (from/to, keyframes,
  expression, start/delay/duration, easing, repeat, yoyo, reverse, composition).
* Animatable camera properties: `camera.zoom`, `camera.fov`,
  `camera.position(.x/.y/.z)`, `camera.target(.x/.y/.z)`,
  `camera.rotation(.x/.y/.z)`.
* An identity camera (`zoom 1`, no pan, no roll) is a zero-cost no-op.
* The camera available inside component instances is not supported; declare it
  on the composition."##;

const LINT_DOC: &str = r##"# Lint / audits

`motionrust lint PROJECT [--composition ID | --timeline ID] [--json]`

Findings have a severity (`error`, `warning`, `info`), a code, a target and a
`fix:` suggestion. Exit code is non-zero when there are errors.

| Code | Severity | Meaning |
| :-- | :-- | :-- |
| `missing_asset` | error | A local asset path does not exist |
| `missing_clip_composition` | error | A timeline clip references an unknown composition |
| `sweep_static` | warning | A composition >= 3s has no visible motion |
| `empty_scene` | warning | A composition has no visible drawable objects |
| `object_offscreen` | warning | An object's box is fully outside the canvas |
| `text_overflow` | warning | A text box overflows the canvas |
| `text_outside_safe_area` | warning | Text extends outside the 80% title-safe box |
| `low_contrast` | warning | Text-only scene text fails WCAG contrast (4.5:1, or 3:1 for >=32px) |
| `clip_overlap` | warning | Two clips overlap on the same timeline track |
| `zero_length_clip` / `zero_duration_timeline` | warning | Empty clip/timeline |

Layout checks skip rotated objects (axis-aligned approximation) and groups.
Contrast checks only run on text-only compositions where the composition
background is the true backdrop."##;

const PREVIEW_DOC: &str = r##"# Live preview server

`motionrust preview PROJECT [--composition ID | --timeline ID] [--port 4173] [--host 127.0.0.1] [--var k=v]`

Serves a small viewer at http://127.0.0.1:4173/ with:

* a frame image rendered on demand by the same deterministic CPU renderer,
* a scrubber, Play/Pause (Space), frame step (←/→),
* a view selector when the project has multiple compositions/timelines,
* `/meta` (JSON metadata) and `/frame?t=1.5&composition=main&format=jpg|png&scale=0.75`.

Only frames requested by the browser are rendered, so iteration needs no full
render. Stop with Ctrl-C."##;

const BLOCKS_DOC: &str = r##"# Block library (catalog / add)

Built-in reusable components ship as include-ready YAML blocks:

```bash
motionrust catalog [--query TEXT] [--tag TAG] [--json]
motionrust add <block-id> [--output FILE]
```

`add` writes the block file (default `blocks/<id>.yaml`). Include it and
instantiate it as a component:

```yaml
includes:
  - path: "blocks/title-card.yaml"
compositions:
  - id: main
    layers:
      - id: content
        objects:
          - id: hero
            type: instance
            component: title_card
            position: [120, 120]
            props:
              title: "MotionRust"
              subtitle: "Declarative motion graphics"
              accent: "#38bdf8"
              start: 0.2
```

Blocks use component props for text/colors/timing (`start`, `seconds`, …) via
two mechanisms: `{{param}}` substitution in text/color/path fields and in
animation `expression:` strings / tween values. Text blocks render with the
project's default font: declare a font asset and set
`project.settings.defaults.font: "@font"`. See `motionrust catalog --json` for
each block's YAML, parameters and description."##;

const BENCHMARK_DOC: &str = r##"# MotionRust capability

`benchmark/` holds a benchmark corpus of representative video categories tracked
against Motion-graphics capabilities (launch film, explainer, captions, data story,
kinetic type, vertical social, slide deck, grade/effects, variables/batch,
block library, and known-gap prototypes such as 3D hero / Lottie).

Run the harness:

```bash
./benchmark/run.sh            # checks + snapshots every benchmark project
./benchmark/run.sh --quick    # compile-check only
```

The manifest is `benchmark/benchmark.json`; report goes to `benchmark/report.json` and
snapshots to `benchmark/out/<id>/`. Entries marked `expected: gap` document
capabilities MotionRust does not have yet (tracked in `benchmark/README.md`)."##;

pub struct Topic {
    pub name: &'static str,
    pub summary: &'static str,
    pub body: &'static str,
}

pub const TOPICS: &[Topic] = &[
    Topic {
        name: "schema",
        summary: "Complete field reference",
        body: SCHEMA_DOC,
    },
    Topic {
        name: "guide",
        summary: "Narrative build guide",
        body: GUIDE_DOC,
    },
    Topic {
        name: "migration",
        summary: "Migrating v1 → v2",
        body: MIGRATION_DOC,
    },
    Topic {
        name: "expressions",
        summary: "Expression & scripting language",
        body: EXPRESSIONS_DOC,
    },
    Topic {
        name: "variables",
        summary: "Project variables & batch render",
        body: VARIABLES_DOC,
    },
    Topic {
        name: "camera",
        summary: "2D composition camera",
        body: CAMERA_DOC,
    },
    Topic {
        name: "lint",
        summary: "Lint audits & codes",
        body: LINT_DOC,
    },
    Topic {
        name: "preview",
        summary: "Live preview server",
        body: PREVIEW_DOC,
    },
    Topic {
        name: "blocks",
        summary: "Built-in block library",
        body: BLOCKS_DOC,
    },
    Topic {
        name: "benchmark",
        summary: "MotionRust capability benchmark",
        body: BENCHMARK_DOC,
    },
];

pub fn list_topics() -> String {
    let mut out = String::from("MotionRust docs topics (use `motionrust docs <topic>`):\n\n");
    for t in TOPICS {
        out.push_str(&format!("  {:<12} {}\n", t.name, t.summary));
    }
    out
}

pub fn topic(name: &str) -> Option<String> {
    let n = name.trim().to_ascii_lowercase();
    let n = n.strip_prefix("docs ").unwrap_or(&n);
    TOPICS
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(n))
        .map(|t| format!("# motionrust docs: {}\n\n{}", t.name, t.body))
}
