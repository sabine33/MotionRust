pub mod ast;
pub mod compiler;
pub mod diagnostics;
pub mod ir;
pub mod units;

pub use compiler::{compile_project_file, compile_project_str, CompileOptions, CompileOutput};
pub use diagnostics::{Diagnostic, DiagnosticLocation, DiagnosticReport, Severity, ValidationMode};
pub use ir::{CompiledComposition, CompiledLayer, CompiledObject, CompiledProject, ObjectKind};

/// Sole supported MotionScript schema identifier.
pub const SCHEMA: &str = "motionrust/v1";

/// Whether a schema header names the supported MotionScript schema.
pub fn is_supported_schema(schema: &str) -> bool {
    matches!(schema.trim(), "motionrust/v1" | "motionrust/v1.0")
}
