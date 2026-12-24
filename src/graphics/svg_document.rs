//! Minimal SVG document reader for `type: svg` objects.
//!
//! Extracts flat shape elements (`path`, `rect`, `circle`, `ellipse`,
//! `line`, `polygon`, `polyline`) with their `d`/`points`/geometry
//! attributes into vector paths in document coordinates. Per-element
//! `fill`/`stroke` attributes are not interpreted in Phase 4 — the
//! object's own style applies to the whole document. Elements that are
//! not flat shapes (`text`, `image`, `use`, nested `svg`, transforms) are
//! reported as skipped so the compiler can diagnose them instead of
//! silently dropping artwork.

use std::collections::BTreeMap;

use super::path::{parse_points_list, parse_svg_path, Path};

#[derive(Debug, Clone, PartialEq)]
pub struct SvgDocument {
    pub paths: Vec<Path>,
    /// Element names that were present but not converted.
    pub skipped_elements: Vec<String>,
    /// `viewBox` as `(min_x, min_y, width, height)` when declared.
    pub view_box: Option<[f64; 4]>,
}

fn attr(attrs: &BTreeMap<String, String>, names: &[&str]) -> Option<String> {
    names.iter().find_map(|n| attrs.get(*n).cloned())
}

fn attr_f64(attrs: &BTreeMap<String, String>, name: &str) -> f64 {
    attr(attrs, &[name])
        .and_then(|v| v.trim().trim_end_matches("px").parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn parse_attrs(tag_inner: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let chars: Vec<char> = tag_inner.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // skip whitespace and stray chars
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let name_start = i;
        while i < chars.len()
            && (chars[i].is_alphanumeric() || chars[i] == '-' || chars[i] == '_' || chars[i] == ':')
        {
            i += 1;
        }
        if name_start == i {
            i += 1;
            continue;
        }
        let name: String = chars[name_start..i]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i < chars.len() && chars[i] == '=' {
            i += 1;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
                let quote = chars[i];
                i += 1;
                let val_start = i;
                while i < chars.len() && chars[i] != quote {
                    i += 1;
                }
                let value: String = chars[val_start..i].iter().collect();
                if i < chars.len() {
                    i += 1;
                }
                out.insert(name, value);
            }
        } else {
            out.insert(name, String::new());
        }
    }
    out
}

/// Parse an SVG document's flat shape elements into vector paths.
pub fn parse_svg_document(text: &str) -> Result<SvgDocument, String> {
    let mut paths: Vec<Path> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut view_box: Option<[f64; 4]> = None;

    // Scan tags crudely but robustly: find '<', read to matching '>' while
    // respecting quoted attribute values.
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != '<' {
            i += 1;
            continue;
        }
        // Comments / declarations / closing tags: skip the whole tag.
        if i + 1 < bytes.len()
            && (bytes[i + 1] == '!' || bytes[i + 1] == '?' || bytes[i + 1] == '/')
        {
            // For comments, skip to -->
            if i + 3 < bytes.len()
                && bytes[i + 1] == '!'
                && bytes[i + 2] == '-'
                && bytes[i + 3] == '-'
            {
                let mut j = i + 4;
                while j + 2 < bytes.len()
                    && !(bytes[j] == '-' && bytes[j + 1] == '-' && bytes[j + 2] == '>')
                {
                    j += 1;
                }
                i = (j + 3).min(bytes.len());
                continue;
            }
            while i < bytes.len() && bytes[i] != '>' {
                i += 1;
            }
            i += 1;
            continue;
        }
        let tag_start = i + 1;
        let mut j = tag_start;
        let mut quote: Option<char> = None;
        while j < bytes.len() {
            let c = bytes[j];
            match quote {
                Some(q) => {
                    if c == q {
                        quote = None;
                    }
                }
                None => {
                    if c == '"' || c == '\'' {
                        quote = Some(c);
                    } else if c == '>' {
                        break;
                    }
                }
            }
            j += 1;
        }
        if j >= bytes.len() {
            break;
        }
        let inner: String = bytes[tag_start..j].iter().collect();
        i = j + 1;

        let mut parts = inner.splitn(2, |c: char| c.is_whitespace());
        let name_raw = parts.next().unwrap_or("").trim_end_matches('/');
        let name = name_raw.to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        let rest = parts.next().unwrap_or("");
        let attrs = parse_attrs(rest);

        match name.as_str() {
            "svg" => {
                if let Some(vb) = attr(&attrs, &["viewbox"]) {
                    if let Ok(nums) = parse_points_list(&vb) {
                        if nums.len() == 2 {
                            view_box = Some([nums[0][0], nums[0][1], nums[1][0], nums[1][1]]);
                        }
                    }
                }
            }
            "path" => {
                if let Some(d) = attr(&attrs, &["d"]) {
                    match parse_svg_path(&d) {
                        Ok(p) => paths.push(p),
                        Err(e) => return Err(format!("invalid SVG path element: {e}")),
                    }
                } else {
                    skipped.push("path (missing d)".to_string());
                }
            }
            "rect" => {
                let x = attr_f64(&attrs, "x");
                let y = attr_f64(&attrs, "y");
                let w = attr_f64(&attrs, "width");
                let h = attr_f64(&attrs, "height");
                let rx = attr_f64(&attrs, "rx");
                paths.push(Path::rect(x, y, w, h, rx));
            }
            "circle" => {
                let cx = attr_f64(&attrs, "cx");
                let cy = attr_f64(&attrs, "cy");
                let r = attr_f64(&attrs, "r");
                paths.push(Path::circle(cx, cy, r));
            }
            "ellipse" => {
                let cx = attr_f64(&attrs, "cx");
                let cy = attr_f64(&attrs, "cy");
                let rx = attr_f64(&attrs, "rx");
                let ry = attr_f64(&attrs, "ry");
                paths.push(Path::ellipse(cx, cy, rx, ry));
            }
            "line" => {
                let x1 = attr_f64(&attrs, "x1");
                let y1 = attr_f64(&attrs, "y1");
                let x2 = attr_f64(&attrs, "x2");
                let y2 = attr_f64(&attrs, "y2");
                paths.push(Path::polyline(&[[x1, y1], [x2, y2]], false));
            }
            "polygon" | "polyline" => {
                if let Some(pts) = attr(&attrs, &["points"]) {
                    match parse_points_list(&pts) {
                        Ok(points) => {
                            paths.push(Path::polyline(&points, name == "polygon"));
                        }
                        Err(e) => return Err(format!("invalid SVG {name} points: {e}")),
                    }
                } else {
                    skipped.push(format!("{name} (missing points)"));
                }
            }
            "g" | "defs" | "title" | "desc" | "metadata" => {
                // Container/metadata elements: children are still scanned.
            }
            other => {
                skipped.push(other.to_string());
            }
        }
    }

    if paths.is_empty() && skipped.is_empty() {
        return Err("SVG document contains no shape elements".to_string());
    }
    Ok(SvgDocument {
        paths,
        skipped_elements: skipped,
        view_box,
    })
}

/// Map document coordinates through a viewBox -> `(width, height)` box
/// transform (identity when no viewBox).
pub fn apply_view_box(
    paths: &[Path],
    view_box: Option<[f64; 4]>,
    width: f64,
    height: f64,
) -> Vec<Path> {
    let Some([vx, vy, vw, vh]) = view_box else {
        return paths.to_vec();
    };
    if vw <= f64::EPSILON || vh <= f64::EPSILON || width <= 0.0 || height <= 0.0 {
        return paths.to_vec();
    }
    let sx = width / vw;
    let sy = height / vh;
    let map = |p: [f64; 2]| [(p[0] - vx) * sx, (p[1] - vy) * sy];
    paths
        .iter()
        .map(|path| {
            let mut out = Path::new();
            for seg in &path.segments {
                use super::path::PathSegment;
                out.segments.push(match *seg {
                    PathSegment::MoveTo(p) => PathSegment::MoveTo(map(p)),
                    PathSegment::LineTo(p) => PathSegment::LineTo(map(p)),
                    PathSegment::CubicTo {
                        control1,
                        control2,
                        end,
                    } => PathSegment::CubicTo {
                        control1: map(control1),
                        control2: map(control2),
                        end: map(end),
                    },
                    PathSegment::QuadTo { control, end } => PathSegment::QuadTo {
                        control: map(control),
                        end: map(end),
                    },
                    PathSegment::Close => PathSegment::Close,
                });
            }
            out
        })
        .collect()
}
