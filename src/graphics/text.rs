//! Typography: font loading (incl. variable-font weights), rich-text
//! layout with alignment, letter spacing, line height and word wrapping,
//! text reveals, text-on-a-path layout, and glyph outlines.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontArc, FontVec, GlyphId, PxScale, ScaleFont, VariableFont};

use crate::lang::units::RgbaColor;

use super::path::Path as VectorPath;

thread_local! {
    static FONT_CACHE: RefCell<HashMap<FontCacheKey, FontArc>> = RefCell::new(HashMap::new());
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FontCacheKey {
    path: PathBuf,
    weight_bits: u64,
}

/// Load (and cache per-thread) a TTF/OTF font. When `weight` is set and the
/// font is a variable font exposing a `wght` axis, the axis is set to that
/// weight; static fonts ignore it.
pub fn load_font_cached(path: &Path, weight: Option<f32>) -> Result<FontArc, String> {
    let key = FontCacheKey {
        path: path.to_path_buf(),
        weight_bits: weight.map(|w| w.to_bits() as u64).unwrap_or(0),
    };
    FONT_CACHE.with(|cache| {
        if let Some(font) = cache.borrow().get(&key) {
            return Ok(font.clone());
        }
        let font = load_font(path, weight)?;
        cache.borrow_mut().insert(key, font.clone());
        Ok(font)
    })
}

pub fn load_font(path: &Path, weight: Option<f32>) -> Result<FontArc, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("failed to read font {}: {e}", path.display()))?;
    let mut font = FontVec::try_from_vec(bytes)
        .map_err(|_| format!("invalid font file: {}", path.display()))?;
    if let Some(w) = weight {
        // No-op (returns false) for static fonts.
        let _ = font.set_variation(b"wght", w);
    }
    Ok(FontArc::new(font))
}

/// Try the primary font path, then each fallback, returning the first that
/// loads. `weight` applies to variable fonts.
pub fn load_font_with_fallbacks(
    primary: &Path,
    fallbacks: &[PathBuf],
    weight: Option<f32>,
) -> Result<FontArc, String> {
    let mut last_err;
    match load_font_cached(primary, weight) {
        Ok(f) => return Ok(f),
        Err(e) => last_err = e,
    }
    for fb in fallbacks {
        match load_font_cached(fb, weight) {
            Ok(f) => return Ok(f),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" | "start" => Ok(TextAlign::Left),
            "center" | "centre" | "middle" => Ok(TextAlign::Center),
            "right" | "end" => Ok(TextAlign::Right),
            other => Err(format!(
                "unsupported text alignment '{other}'; expected left, center, or right"
            )),
        }
    }
}

/// A styled run of text (one entry per rich-text span).
#[derive(Debug, Clone)]
pub struct StyledRun {
    pub text: String,
    pub font: FontArc,
    pub font_size: f64,
    /// `None` inherits the object-level text color at draw time.
    pub color: Option<RgbaColor>,
}

#[derive(Debug, Clone)]
pub struct LayoutOptions {
    pub align: TextAlign,
    pub letter_spacing: f64,
    /// Line height as a multiple of the line's font size.
    pub line_height: f64,
    /// Width of the containing box (for alignment). Ignored when 0.
    pub box_width: f64,
    /// Word-wrap width, when wrapping is enabled.
    pub max_width: Option<f64>,
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            align: TextAlign::Left,
            letter_spacing: 0.0,
            line_height: 1.2,
            box_width: 0.0,
            max_width: None,
        }
    }
}

/// One positioned glyph in a laid-out line. `x` is the pen position
/// (baseline origin) relative to the text box origin, already including
/// the alignment offset for its line.
#[derive(Debug, Clone)]
pub struct PositionedGlyph {
    pub ch: char,
    pub glyph_id: GlyphId,
    pub font: FontArc,
    pub font_size: f64,
    pub run_index: usize,
    pub x: f64,
    /// Sequential glyph index across the whole text (reveal "characters").
    pub char_index: usize,
    /// Word index across the whole text (words split on whitespace).
    pub word_index: usize,
    pub line_index: usize,
}

#[derive(Debug, Clone)]
pub struct TextLine {
    pub glyphs: Vec<PositionedGlyph>,
    pub width: f64,
    pub start_x: f64,
    /// Baseline y relative to the text box top.
    pub baseline_y: f64,
    /// Largest font ascent (px) among glyphs in this line.
    pub ascent: f64,
    /// Line box height (px).
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct TextLayout {
    pub lines: Vec<TextLine>,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
struct StyledChar {
    ch: char,
    font: FontArc,
    font_size: f64,
    run_index: usize,
}

fn scaled_advance(font: &FontArc, size: f64, ch: char) -> (GlyphId, f64) {
    let gid = font.glyph_id(ch);
    let scaled = font.as_scaled(size as f32);
    (gid, scaled.h_advance(gid) as f64)
}

fn kern_between(
    prev: Option<&StyledChar>,
    prev_gid: GlyphId,
    cur: &StyledChar,
    cur_gid: GlyphId,
) -> f64 {
    if let Some(prev) = prev {
        // Kerning is applied within a run at a uniform size (FontArc has no
        // public identity, and cross-run kerning is a negligible detail).
        if prev.run_index == cur.run_index && prev.font_size == cur.font_size {
            let scaled = cur.font.as_scaled(cur.font_size as f32);
            return scaled.kern(prev_gid, cur_gid) as f64;
        }
    }
    0.0
}

/// Measure a single line of styled text (no wrapping/newlines).
pub fn measure_line(runs: &[StyledRun], letter_spacing: f64) -> f64 {
    let mut width = 0.0;
    let mut prev: Option<(StyledChar, GlyphId)> = None;
    let mut first = true;
    for (run_index, run) in runs.iter().enumerate() {
        for ch in run.text.chars() {
            let sc = StyledChar {
                ch,
                font: run.font.clone(),
                font_size: run.font_size,
                run_index,
            };
            let (gid, adv) = scaled_advance(&sc.font, sc.font_size, ch);
            if !first {
                width += letter_spacing;
            }
            first = false;
            if let Some((psc, pgid)) = &prev {
                width += kern_between(Some(psc), *pgid, &sc, gid);
            }
            width += adv;
            prev = Some((sc, gid));
        }
    }
    width
}

/// Lay out styled runs into lines with alignment, letter spacing, line
/// height, and optional word wrapping. Coordinates are relative to the
/// text box top-left.
pub fn layout_text(runs: &[StyledRun], opts: &LayoutOptions) -> TextLayout {
    // Flatten to styled chars with global char/word indices.
    let mut chars: Vec<StyledChar> = Vec::new();
    for (run_index, run) in runs.iter().enumerate() {
        for ch in run.text.chars() {
            chars.push(StyledChar {
                ch,
                font: run.font.clone(),
                font_size: run.font_size,
                run_index,
            });
        }
    }

    // Split into paragraphs on '\n', and assign word indices.
    let mut paragraphs: Vec<Vec<StyledChar>> = Vec::new();
    let mut current_para: Vec<StyledChar> = Vec::new();
    for c in chars {
        if c.ch == '\n' {
            paragraphs.push(std::mem::take(&mut current_para));
        } else {
            current_para.push(c);
        }
    }
    paragraphs.push(current_para);

    let wrap_width = opts.max_width.filter(|w| *w > 0.0);
    let mut lines: Vec<TextLine> = Vec::new();
    let mut y_cursor = 0.0;
    let mut char_counter = 0usize;
    let mut word_counter = 0i64;

    for para in &paragraphs {
        // Build visual lines (lists of styled chars) for this paragraph.
        let visual_lines: Vec<Vec<StyledChar>> = if let Some(max_w) = wrap_width {
            wrap_paragraph(para, max_w, opts.letter_spacing)
        } else {
            vec![para.clone()]
        };
        for line_chars in visual_lines {
            // Trim trailing spaces for width/alignment purposes but keep
            // interior spaces as glyphs.
            let mut glyphs: Vec<PositionedGlyph> = Vec::new();
            let mut pen = 0.0;
            let mut prev: Option<(StyledChar, GlyphId)> = None;
            let mut line_ascent = 0.0f64;
            let mut line_size = 0.0f64;
            let mut in_word = false;
            for sc in &line_chars {
                let is_space = sc.ch == ' ' || sc.ch == '\t';
                if is_space {
                    if in_word {
                        word_counter += 1;
                        in_word = false;
                    }
                } else {
                    in_word = true;
                }
                let (gid, adv) = scaled_advance(&sc.font, sc.font_size, sc.ch);
                let kern = match &prev {
                    Some((psc, pgid)) => kern_between(Some(psc), *pgid, sc, gid),
                    None => 0.0,
                };
                if prev.is_some() {
                    pen += opts.letter_spacing;
                }
                pen += kern;
                let ascent = sc.font.as_scaled(sc.font_size as f32).ascent() as f64;
                line_ascent = line_ascent.max(ascent);
                line_size = line_size.max(sc.font_size);
                glyphs.push(PositionedGlyph {
                    ch: sc.ch,
                    glyph_id: gid,
                    font: sc.font.clone(),
                    font_size: sc.font_size,
                    run_index: sc.run_index,
                    x: pen,
                    char_index: char_counter,
                    word_index: word_counter.max(0) as usize,
                    line_index: lines.len(),
                });
                char_counter += 1;
                pen += adv;
                prev = Some((sc.clone(), gid));
            }
            let height = (line_size * opts.line_height).max(line_ascent);
            let baseline_y = y_cursor + line_ascent;
            // Trailing whitespace does not count toward the visible width.
            let mut visible_width = pen;
            while let Some(last) = glyphs.last() {
                if last.ch == ' ' || last.ch == '\t' {
                    let (_, adv) = scaled_advance(&last.font, last.font_size, last.ch);
                    visible_width -= adv + opts.letter_spacing;
                    glyphs.pop();
                } else {
                    break;
                }
            }
            let align_box = opts.box_width.max(visible_width);
            let start_x = match opts.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => (align_box - visible_width) / 2.0,
                TextAlign::Right => align_box - visible_width,
            };
            for g in &mut glyphs {
                g.x += start_x;
            }
            // Rebuild a clean line without the popped trailing glyphs.
            lines.push(TextLine {
                glyphs,
                width: visible_width,
                start_x,
                baseline_y,
                ascent: line_ascent,
                height,
            });
            y_cursor += height;
        }
        word_counter += 1; // paragraph break ends any word
    }

    let width = lines
        .iter()
        .map(|l| l.start_x + l.width)
        .fold(0.0, f64::max);
    TextLayout {
        lines,
        width,
        height: y_cursor,
    }
}

fn wrap_paragraph(
    para: &[StyledChar],
    max_width: f64,
    letter_spacing: f64,
) -> Vec<Vec<StyledChar>> {
    let measure = |chars: &[StyledChar]| -> f64 {
        let mut w = 0.0;
        let mut prev: Option<(StyledChar, GlyphId)> = None;
        for sc in chars {
            let (gid, adv) = scaled_advance(&sc.font, sc.font_size, sc.ch);
            if prev.is_some() {
                w += letter_spacing;
            }
            if let Some((psc, pgid)) = &prev {
                w += kern_between(Some(psc), *pgid, sc, gid);
            }
            w += adv;
            prev = Some((sc.clone(), gid));
        }
        w
    };

    // Split into words (whitespace separators attach to the following word
    // start handling: we keep single spaces between words on the same line).
    let mut words: Vec<Vec<StyledChar>> = Vec::new();
    let mut word: Vec<StyledChar> = Vec::new();
    for sc in para {
        if sc.ch == ' ' || sc.ch == '\t' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(sc.clone());
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    if words.is_empty() {
        return vec![Vec::new()];
    }

    let space_char = |template: &StyledChar| StyledChar {
        ch: ' ',
        font: template.font.clone(),
        font_size: template.font_size,
        run_index: template.run_index,
    };

    let mut lines: Vec<Vec<StyledChar>> = Vec::new();
    let mut current: Vec<StyledChar> = Vec::new();
    for w in words {
        if measure(&w) > max_width {
            // Over-long word: flush current, then hard-break by characters.
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut chunk: Vec<StyledChar> = Vec::new();
            for sc in &w {
                let mut trial = chunk.clone();
                trial.push(sc.clone());
                if !chunk.is_empty() && measure(&trial) > max_width {
                    lines.push(std::mem::take(&mut chunk));
                }
                chunk.push(sc.clone());
            }
            if !chunk.is_empty() {
                lines.push(chunk);
            }
            continue;
        }
        if current.is_empty() {
            current = w.clone();
            continue;
        }
        let mut trial = current.clone();
        trial.push(space_char(&w[0]));
        trial.extend(w.iter().cloned());
        if measure(&trial) <= max_width {
            current = trial;
        } else {
            lines.push(std::mem::take(&mut current));
            current = w.clone();
        }
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RevealMode {
    #[default]
    None,
    Characters,
    Words,
    Lines,
}

impl RevealMode {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" | "off" => Ok(RevealMode::None),
            "characters" | "character" | "chars" | "letters" => Ok(RevealMode::Characters),
            "words" | "word" => Ok(RevealMode::Words),
            "lines" | "line" => Ok(RevealMode::Lines),
            other => Err(format!(
                "unsupported text reveal mode '{other}'; expected none, characters, words, or lines"
            )),
        }
    }
}

/// Filter glyphs by reveal progress in `0.0..=1.0` for the given mode.
/// Character mode reveals glyphs by sequential index; word mode reveals
/// whole words (space-separated); line mode reveals whole lines.
pub fn visible_glyphs(
    layout: &TextLayout,
    mode: RevealMode,
    progress: f64,
) -> Vec<&PositionedGlyph> {
    let progress = progress.clamp(0.0, 1.0);
    if mode == RevealMode::None || progress >= 1.0 {
        return layout.lines.iter().flat_map(|l| l.glyphs.iter()).collect();
    }
    let total_units = match mode {
        RevealMode::None => 0,
        RevealMode::Characters => layout.lines.iter().map(|l| l.glyphs.len()).sum(),
        RevealMode::Words => layout
            .lines
            .iter()
            .flat_map(|l| l.glyphs.iter())
            .map(|g| g.word_index)
            .max()
            .map(|m| m + 1)
            .unwrap_or(0),
        RevealMode::Lines => layout.lines.len(),
    };
    if total_units == 0 {
        return Vec::new();
    }
    let revealed = (progress * total_units as f64).floor() as usize;
    layout
        .lines
        .iter()
        .flat_map(|l| l.glyphs.iter())
        .filter(|g| {
            let unit = match mode {
                RevealMode::Characters => g.char_index,
                RevealMode::Words => g.word_index,
                RevealMode::Lines => g.line_index,
                RevealMode::None => 0,
            };
            unit < revealed
        })
        .collect()
}

/// Glyph outline as a [`VectorPath`] in pixel space with the glyph origin
/// (pen position on the baseline) at `(0, 0)` and y growing downward.
/// Returns an empty path for glyphs without outlines (e.g. spaces).
pub fn glyph_outline_path(font: &FontArc, glyph_id: GlyphId, font_size: f64) -> VectorPath {
    use ab_glyph::{Font as _, OutlineCurve};
    let Some(outline) = font.outline(glyph_id) else {
        return VectorPath::new();
    };
    let factor = font
        .as_scaled(PxScale::from(font_size as f32))
        .scale_factor();
    let mut path = VectorPath::new();
    let mut current: Option<[f64; 2]> = None;
    let conv = |p: ab_glyph::Point| {
        [
            p.x as f64 * factor.horizontal as f64,
            -p.y as f64 * factor.vertical as f64,
        ]
    };
    for curve in &outline.curves {
        match *curve {
            OutlineCurve::Line(p0, p1) => {
                let a = conv(p0);
                let b = conv(p1);
                match current {
                    Some(cur) if (cur[0] - a[0]).abs() < 1e-9 && (cur[1] - a[1]).abs() < 1e-9 => {
                        path.line_to(b);
                    }
                    _ => {
                        path.move_to(a);
                        path.line_to(b);
                    }
                }
                current = Some(b);
            }
            OutlineCurve::Quad(p0, p1, p2) => {
                let a = conv(p0);
                let c = conv(p1);
                let b = conv(p2);
                match current {
                    Some(cur) if (cur[0] - a[0]).abs() < 1e-9 && (cur[1] - a[1]).abs() < 1e-9 => {
                        path.quad_to(c, b);
                    }
                    _ => {
                        path.move_to(a);
                        path.quad_to(c, b);
                    }
                }
                current = Some(b);
            }
            OutlineCurve::Cubic(p0, p1, p2, p3) => {
                let a = conv(p0);
                let c1 = conv(p1);
                let c2 = conv(p2);
                let b = conv(p3);
                match current {
                    Some(cur) if (cur[0] - a[0]).abs() < 1e-9 && (cur[1] - a[1]).abs() < 1e-9 => {
                        path.cubic_to(c1, c2, b);
                    }
                    _ => {
                        path.move_to(a);
                        path.cubic_to(c1, c2, b);
                    }
                }
                current = Some(b);
            }
        }
    }
    path
}

/// One glyph placed along a path (for text-on-path rendering).
#[derive(Debug, Clone)]
pub struct PathGlyph {
    pub ch: char,
    pub glyph_id: GlyphId,
    pub font: FontArc,
    pub font_size: f64,
    pub run_index: usize,
    pub char_index: usize,
    /// Point on the path (local coords) where the glyph baseline origin sits.
    pub point: [f64; 2],
    /// Tangent angle in radians (y-down; glyphs rotate by this).
    pub angle_rad: f64,
}

/// Lay out styled runs along the (first) flattened subpath of `path_subs`,
/// starting `start_offset` px along the path. Glyphs that would fall past
/// the end of the path are omitted. Explicit newlines are treated as
/// spaces (text-on-path is a single line).
pub fn layout_on_path(
    runs: &[StyledRun],
    path_subs: &[super::path::SubPath],
    letter_spacing: f64,
    start_offset: f64,
) -> Vec<PathGlyph> {
    let Some(sub) = path_subs.first() else {
        return Vec::new();
    };
    let total = sub.length();
    if total <= f64::EPSILON {
        return Vec::new();
    }
    let mut out: Vec<PathGlyph> = Vec::new();
    let mut pen_arc = start_offset.max(0.0);
    let mut prev: Option<(StyledChar, GlyphId)> = None;
    let mut char_index = 0usize;
    for (run_index, run) in runs.iter().enumerate() {
        for ch_raw in run.text.chars() {
            let ch = if ch_raw == '\n' { ' ' } else { ch_raw };
            let sc = StyledChar {
                ch,
                font: run.font.clone(),
                font_size: run.font_size,
                run_index,
            };
            let (gid, adv) = scaled_advance(&sc.font, sc.font_size, ch);
            if prev.is_some() {
                pen_arc += letter_spacing;
            }
            if let Some((psc, pgid)) = &prev {
                pen_arc += kern_between(Some(psc), *pgid, &sc, gid);
            }
            if pen_arc > total {
                return out;
            }
            let (point, tangent) = sub
                .point_at_length(pen_arc.min(total))
                .unwrap_or((sub.points[0], [1.0, 0.0]));
            out.push(PathGlyph {
                ch,
                glyph_id: gid,
                font: sc.font.clone(),
                font_size: sc.font_size,
                run_index,
                char_index,
                point,
                angle_rad: tangent[1].atan2(tangent[0]),
            });
            pen_arc += adv;
            prev = Some((sc, gid));
            char_index += 1;
        }
    }
    out
}
