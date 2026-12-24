use anyhow::{bail, Result};
use std::fmt;
use std::path::Path;

use super::ast::ProjectAst;
use super::diagnostics::{Diagnostic, DiagnosticLocation, DiagnosticReport};

pub const LATEST_SCHEMA: &str = "motionrust/v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SchemaVersion {
    V1,
    V2,
}

impl SchemaVersion {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim() {
            "motionrust/v1" | "motionrust/v1.0" => Ok(SchemaVersion::V1),
            "motionrust/v2" | "motionrust/v2.0" => Ok(SchemaVersion::V2),
            other => Err(format!(
                "unsupported schema '{other}'; supported schemas: motionrust/v1, motionrust/v2"
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SchemaVersion::V1 => "motionrust/v1",
            SchemaVersion::V2 => "motionrust/v2",
        }
    }
}

impl fmt::Display for SchemaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Migrates a parsed `ProjectAst` in memory to the latest schema representation.
pub fn migrate_project_ast(
    ast: &mut ProjectAst,
    project_path: &Path,
    report: &mut DiagnosticReport,
) -> Option<SchemaVersion> {
    match SchemaVersion::parse(&ast.schema) {
        Ok(SchemaVersion::V1) => {
            report.push(
                Diagnostic::info(
                    "I001",
                    format!(
                        "schema '{}' automatically migrated to '{}' in memory",
                        ast.schema, LATEST_SCHEMA
                    ),
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_property("schema"),
                )
                .with_hint("Run `motionrust migrate <project.yaml>` to upgrade the file on disk."),
            );
            ast.schema = LATEST_SCHEMA.to_string();
            Some(SchemaVersion::V1)
        }
        Ok(SchemaVersion::V2) => Some(SchemaVersion::V2),
        Err(msg) => {
            report.push(
                Diagnostic::error(
                    "E001",
                    msg,
                    DiagnosticLocation::default()
                        .with_file(project_path)
                        .with_property("schema"),
                )
                .with_hint("Set `schema: motionrust/v2` (or `motionrust/v1` for legacy projects)."),
            );
            None
        }
    }
}

/// Migrates a YAML project/composition document string from v1 to v2.
pub fn migrate_yaml_text(input: &str) -> Result<(String, Vec<String>)> {
    let mut doc: serde_yaml::Value = serde_yaml::from_str(input)?;
    let mut notes = Vec::new();

    let map = match doc.as_mapping_mut() {
        Some(m) => m,
        None => bail!("expected YAML mapping at document root"),
    };

    let schema_key = serde_yaml::Value::String("schema".to_string());
    if let Some(schema_val) = map.get_mut(&schema_key) {
        if let Some(s) = schema_val.as_str().map(str::to_string) {
            match SchemaVersion::parse(&s) {
                Ok(SchemaVersion::V1) => {
                    *schema_val = serde_yaml::Value::String(LATEST_SCHEMA.to_string());
                    notes.push(format!("Updated schema from '{s}' to '{LATEST_SCHEMA}'"));
                }
                Ok(SchemaVersion::V2) => {
                    notes.push("Already on motionrust/v2".to_string());
                }
                Err(e) => bail!("{e}"),
            }
        }
    } else {
        // Composition file without explicit schema header: wrap top-level `objects` into `layers` if present.
        let objects_key = serde_yaml::Value::String("objects".to_string());
        let layers_key = serde_yaml::Value::String("layers".to_string());
        if map.contains_key(&objects_key) && !map.contains_key(&layers_key) {
            if let Some(objs) = map.remove(&objects_key) {
                let mut layer = serde_yaml::Mapping::new();
                layer.insert(
                    serde_yaml::Value::String("id".to_string()),
                    serde_yaml::Value::String("default".to_string()),
                );
                layer.insert(
                    serde_yaml::Value::String("name".to_string()),
                    serde_yaml::Value::String("Default Layer".to_string()),
                );
                layer.insert(
                    serde_yaml::Value::String("order".to_string()),
                    serde_yaml::Value::Number(0.into()),
                );
                layer.insert(objects_key, objs);
                map.insert(
                    layers_key,
                    serde_yaml::Value::Sequence(vec![serde_yaml::Value::Mapping(layer)]),
                );
                notes.push(
                    "Wrapped top-level `objects` into explicit `layers[default]`".to_string(),
                );
            }
        }
    }

    let out = serde_yaml::to_string(&doc)?;
    Ok((out, notes))
}
