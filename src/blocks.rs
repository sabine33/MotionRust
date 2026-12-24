//! Built-in block library: reusable MotionScript components (titles, lower
//! thirds, stat cards, caption pills, …) shipped as include-ready YAML files.
//!
//! `motionrust catalog` lists them; `motionrust add <id>` writes the block to a
//! file you can `include:` from a project and instantiate with `type: instance`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Block {
    pub id: &'static str,
    pub name: &'static str,
    pub component: &'static str,
    pub tags: &'static [&'static str],
    pub description: &'static str,
    pub yaml: &'static str,
}

/// All built-in blocks. YAML files live in `blocks/<id>.yaml` at the repo root
/// and are embedded in the binary at compile time.
pub static BLOCKS: &[Block] = &[
    Block {
        id: "title-card",
        name: "Title Card",
        component: "title_card",
        tags: &["title", "intro", "kinetic-type", "opener"],
        description: "Accent bar + animated headline and subtitle with staggered entrance.",
        yaml: include_str!("../blocks/title-card.yaml"),
    },
    Block {
        id: "lower-third",
        name: "Lower Third",
        component: "lower_third",
        tags: &["overlay", "name", "talking-head", "news"],
        description: "Animated name/role bar for lower-third identification over footage.",
        yaml: include_str!("../blocks/lower-third.yaml"),
    },
    Block {
        id: "stat-card",
        name: "Stat Card",
        component: "stat_card",
        tags: &["data", "metric", "kpi", "card"],
        description: "Big number + label card with accent underline and entrance motion.",
        yaml: include_str!("../blocks/stat-card.yaml"),
    },
    Block {
        id: "caption-pill",
        name: "Caption Pill",
        component: "caption_pill",
        tags: &["caption", "subtitle", "social", "overlay"],
        description: "Centered rounded caption pill with accent dot, timed in/out.",
        yaml: include_str!("../blocks/caption-pill.yaml"),
    },
    Block {
        id: "progress-bar",
        name: "Progress Bar",
        component: "progress_bar",
        tags: &["data", "progress", "load", "bar"],
        description: "Label + track + animated fill bar driven by a 0..1 value.",
        yaml: include_str!("../blocks/progress-bar.yaml"),
    },
    Block {
        id: "quote-card",
        name: "Quote Card",
        component: "quote_card",
        tags: &["quote", "testimonial", "card", "editorial"],
        description: "Quote panel with accent quotation mark and attribution.",
        yaml: include_str!("../blocks/quote-card.yaml"),
    },
    Block {
        id: "cta-pill",
        name: "CTA Pill",
        component: "cta_pill",
        tags: &["cta", "button", "call-to-action", "end-card"],
        description: "Rounded call-to-action pill with pop-in motion and centered label.",
        yaml: include_str!("../blocks/cta-pill.yaml"),
    },
    Block {
        id: "chapter-card",
        name: "Chapter Card",
        component: "chapter_card",
        tags: &["chapter", "section", "title", "break"],
        description: "Numbered chapter opener with rule, title and kicker label.",
        yaml: include_str!("../blocks/chapter-card.yaml"),
    },
    Block {
        id: "glow-orb",
        name: "Glow Orb",
        component: "glow_orb",
        tags: &["background", "glow", "ambient", "decor"],
        description: "Soft glowing orb with subtle breathing scale animation.",
        yaml: include_str!("../blocks/glow-orb.yaml"),
    },
];

pub fn find_block(id: &str) -> Option<&'static Block> {
    let norm = id.trim().trim_start_matches("block:");
    BLOCKS.iter().find(|b| {
        b.id.eq_ignore_ascii_case(norm)
            || b.component.eq_ignore_ascii_case(norm)
            || b.name.eq_ignore_ascii_case(norm)
    })
}

/// Filter the catalog by free-text query and/or tag.
pub fn filter_blocks<'a>(query: Option<&str>, tag: Option<&str>) -> Vec<&'a Block> {
    let q = query.map(|s| s.to_ascii_lowercase());
    BLOCKS
        .iter()
        .filter(|b| {
            if let Some(q) = &q {
                let hay = format!("{} {} {} {}", b.id, b.name, b.description, b.tags.join(" "))
                    .to_ascii_lowercase();
                if !hay.contains(q) {
                    return false;
                }
            }
            if let Some(t) = tag {
                if !b.tags.iter().any(|x| x.eq_ignore_ascii_case(t.trim())) {
                    return false;
                }
            }
            true
        })
        .collect()
}

/// Usage snippet printed after `add` (and shown in `catalog --json`).
pub fn usage_snippet(block: &Block) -> String {
    format!(
        "include the block file, then instantiate it:\n\n  includes:\n    - path: \"blocks/{id}.yaml\"\n\n  compositions:\n    - id: main\n      layers:\n        - id: content\n          objects:\n            - id: intro\n              type: instance\n              component: {component}\n              position: [160, 160]\n              props:\n                ...  # see catalog --json for parameters",
        id = block.id,
        component = block.component
    ) + "\n\nNote: text blocks render with the project's default font — set\n  project.settings.defaults.font: \"@font\" (with a font asset declared)."
}

/// Write a built-in block to `output` (default `blocks/<id>.yaml`).
pub fn add_block(id: &str, output: Option<&Path>) -> Result<(PathBuf, &'static Block)> {
    let block = find_block(id).ok_or_else(|| {
        anyhow!("unknown block '{id}'. Run `motionrust catalog` to list available blocks.")
    })?;
    let target = match output {
        Some(p) if p.is_dir() => p.join(format!("{}.yaml", block.id)),
        Some(p) => p.to_path_buf(),
        None => PathBuf::from("blocks").join(format!("{}.yaml", block.id)),
    };
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
    }
    fs::write(&target, block.yaml).with_context(|| format!("writing {}", target.display()))?;
    Ok((target, block))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_blocks() {
        let mut ids: Vec<&str> = BLOCKS.iter().map(|b| b.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BLOCKS.len());
        assert!(BLOCKS.len() >= 8);
    }

    #[test]
    fn filter_by_tag_and_query() {
        assert!(filter_blocks(Some("caption"), None)
            .iter()
            .any(|b| b.id == "caption-pill"));
        assert!(filter_blocks(None, Some("data"))
            .iter()
            .any(|b| b.id == "stat-card"));
    }
}
