//! 2D graphics and typography: vector paths, paints (fills, gradients,
//! patterns, strokes), a deterministic software rasterizer, and text
//! layout. This module is renderer-agnostic pure geometry/paint math plus
//! rasterization into [`image::RgbaImage`] canvases.

pub mod paint;
pub mod path;
pub mod raster;
pub mod svg_document;
pub mod text;

pub use paint::{FillRule, LineCap, LineJoin, Paint, PaintStop, Spread, StrokePaint};
pub use path::{parse_svg_path, trim_subpaths, Path, PathSegment, SubPath};
pub use raster::{draw_textured_quad, fill_subpaths, stroke_subpaths, Affine};
pub use text::{
    glyph_outline_path, layout_on_path, layout_text, load_font, load_font_cached,
    load_font_with_fallbacks, measure_line, visible_glyphs, LayoutOptions, PathGlyph,
    PositionedGlyph, RevealMode, StyledRun, TextAlign, TextLayout,
};
