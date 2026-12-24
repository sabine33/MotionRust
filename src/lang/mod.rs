pub mod ast;
pub mod compiler;
pub mod diagnostics;
pub mod ir;
pub mod migrate;
pub mod units;

pub use compiler::{compile_project_file, compile_project_str, CompileOptions, CompileOutput};
pub use diagnostics::{Diagnostic, DiagnosticLocation, DiagnosticReport, Severity, ValidationMode};
pub use ir::{CompiledComposition, CompiledLayer, CompiledObject, CompiledProject, ObjectKind};
pub use migrate::{migrate_yaml_text, SchemaVersion, LATEST_SCHEMA};
