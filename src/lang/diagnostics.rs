use std::fmt;
use std::path::PathBuf;

/// Validation mode controlling whether non-fatal issues are errors or warnings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValidationMode {
    #[default]
    Strict,
    Permissive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Info => write!(f, "info"),
            Severity::Warning => write!(f, "warning"),
            Severity::Error => write!(f, "error"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiagnosticLocation {
    pub file: Option<PathBuf>,
    pub composition: Option<String>,
    pub layer: Option<String>,
    pub object: Option<String>,
    pub property: Option<String>,
}

impl DiagnosticLocation {
    pub fn with_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.file = Some(file.into());
        self
    }

    pub fn with_composition(mut self, id: impl Into<String>) -> Self {
        self.composition = Some(id.into());
        self
    }

    pub fn with_layer(mut self, id: impl Into<String>) -> Self {
        self.layer = Some(id.into());
        self
    }

    pub fn with_object(mut self, id: impl Into<String>) -> Self {
        self.object = Some(id.into());
        self
    }

    pub fn with_property(mut self, prop: impl Into<String>) -> Self {
        self.property = Some(prop.into());
        self
    }
}

impl fmt::Display for DiagnosticLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if let Some(file) = &self.file {
            parts.push(file.display().to_string());
        }
        if let Some(comp) = &self.composition {
            parts.push(format!("composition[{comp}]"));
        }
        if let Some(layer) = &self.layer {
            parts.push(format!("layer[{layer}]"));
        }
        if let Some(obj) = &self.object {
            parts.push(format!("object[{obj}]"));
        }
        if let Some(prop) = &self.property {
            parts.push(prop.clone());
        }
        if parts.is_empty() {
            write!(f, "<project>")
        } else {
            write!(f, "{}", parts.join(" -> "))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub location: DiagnosticLocation,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn error(
        code: &'static str,
        message: impl Into<String>,
        location: DiagnosticLocation,
    ) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            location,
            hint: None,
        }
    }

    pub fn warning(
        code: &'static str,
        message: impl Into<String>,
        location: DiagnosticLocation,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            message: message.into(),
            location,
            hint: None,
        }
    }

    pub fn info(
        code: &'static str,
        message: impl Into<String>,
        location: DiagnosticLocation,
    ) -> Self {
        Self {
            severity: Severity::Info,
            code,
            message: message.into(),
            location,
            hint: None,
        }
    }

    /// Emits an error in Strict mode, or a warning in Permissive mode.
    pub fn mode_based(
        mode: ValidationMode,
        code: &'static str,
        message: impl Into<String>,
        location: DiagnosticLocation,
    ) -> Self {
        let severity = match mode {
            ValidationMode::Strict => Severity::Error,
            ValidationMode::Permissive => Severity::Warning,
        };
        Self {
            severity,
            code,
            message: message.into(),
            location,
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}[{}]: {} (at {})",
            self.severity, self.code, self.message, self.location
        )?;
        if let Some(hint) = &self.hint {
            write!(f, "\n  hint: {hint}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct DiagnosticReport {
    pub diagnostics: Vec<Diagnostic>,
}

impl DiagnosticReport {
    pub fn push(&mut self, diag: Diagnostic) {
        self.diagnostics.push(diag);
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count()
    }

    pub fn format_all(&self) -> String {
        self.diagnostics
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }
}
