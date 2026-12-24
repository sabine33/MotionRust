# Graphics & Typography Showcase

Phase 4 example: the full 2D graphics and typography system driven purely
by MotionScript YAML. Two compositions live in this project:

- **`showcase`** (external file `compositions/showcase.yaml`) — a rounded
  rectangle panel with a diagonal linear gradient and dashed stroke, a
  radial-gradient ellipse, a rocking hexagon with a two-pass glow/outline
  stroke, a counter-rotating star, a dashed freeform Bézier wave with
  trimmed ends, a statically morphed blob path, checker/stripe pattern
  swatches, a diagonally clipped bar, an SVG document badge (ring + star
  from `assets/badge.svg` with `fill_rule: evenodd` and a gradient fill),
  and typography: a letter-spaced character-reveal heading (font resolved
  through the `fonts:` registry), rich-text spans, a wrapped paragraph,
  and text on a curve.
- **`logo`** (inline in `video.yaml`) — an animated logo: a spinning
  two-stop gradient star inside a counter-rotating dashed ring, with a
  character-revealed, centered wordmark.

The `DejaVu Sans` font is registered both as an asset (`@heading_font`)
and in the Phase 4 font registry (`fonts:`), exercised via
`font_family`/`font_weight` resolution on the heading.

## Try it

```bash
cargo run -- check examples/graphics-typography/video.yaml
cargo run -- frame examples/graphics-typography/video.yaml --composition showcase --time 2.5 --output showcase.png
cargo run -- frame examples/graphics-typography/video.yaml --composition logo --time 1.2 --output logo.png
cargo run -- render examples/graphics-typography/video.yaml --composition logo --output logo-frames
```

## Features exercised

- **Shapes:** `rounded-rect`, `ellipse`, `polygon` (`sides`), `star`
  (`star_points`, `inner_radius`), `path` (cubic/smooth Bézier, quadratic),
  `svg` (document asset with `viewBox`).
- **Paints:** linear and radial gradients with multi-stop color ramps,
  checker and stripe patterns, solid colors, palette tokens.
- **Strokes:** solid and dashed strokes, `dash`, `cap: round`, `join: round`,
  and multi-pass `strokes:` arrays.
- **Path operations:** `modifiers: [{ type: trim_path }]`, baked
  `morph_path` + `morph`, `clip_path`, `fill_rule: evenodd`.
- **Typography:** `align`, `letter_spacing`, `line_height`, `wrap` via
  object `size`, rich-text `spans` with per-span colors, `text_reveal`
  (`characters`), `text_path` + `text_path_offset` (text on a curve), and
  the `fonts:` registry with `font_family`/`font_weight`.
- **Animation:** anchor-centered `rotation` (star, ring, hexagon), with the
  renderer consuming only evaluated object state.
