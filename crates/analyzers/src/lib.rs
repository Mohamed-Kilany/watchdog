//! Pluggable analyzer engine. See `docs/analysis.md` and TASK.md M7.
//!
//! The framework in this crate is analyzer-agnostic:
//!
//! - [`Analyzer`] is the plug-in contract (id, inputs, parameter schema, run).
//! - [`Registry`] holds the analyzers compiled into the host.
//! - [`runner::run`] selects analyzers, validates parameters, executes them
//!   with cooperative cancellation and progress events, and stores a versioned
//!   JSON report plus a standalone HTML rendering.
//! - [`FileReportStore`] persists reports under `<data_dir>/reports`.
//!
//! The published report contract is `docs/report-schema.json`, embedded here as
//! [`REPORT_SCHEMA_JSON`] so host tests validate against the exact file users read.

#![warn(missing_docs)]

pub mod builtin;
pub mod context;
pub mod error;
pub mod html;
pub mod inputs;
pub mod params;
pub mod registry;
pub mod report;
pub mod runner;
pub mod store;

/// The published JSON Schema for stored reports (`docs/report-schema.json`).
pub const REPORT_SCHEMA_JSON: &str = include_str!("../../../docs/report-schema.json");

pub use context::{CancellationToken, ProgressEvent, ProgressSink, RunContext};
pub use error::{AnalyzerError, Result};
pub use inputs::{kind_for_path, AnalyzerInput};
pub use registry::{Analyzer, AnalyzerInfo, Registry};
pub use report::{
    AnalyzerOutcome, AnalyzerReport, AnalyzerStatus, Finding, FindingCounts, InputKind, InputRef,
    Report, RunStatus, Severity, Summary, REPORT_SCHEMA, REPORT_VERSION,
};
pub use runner::{run, RunOptions};
pub use store::{FileReportStore, ReportPaths, StoredReport};

/// Parse the embedded report schema.
#[must_use]
pub fn report_schema() -> serde_json::Value {
    serde_json::from_str(REPORT_SCHEMA_JSON).expect("embedded report schema is valid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn embedded_schema_is_a_valid_document() {
        let schema = report_schema();
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert!(jsonschema::meta::is_valid(&schema));
        let validator = jsonschema::validator_for(&schema).expect("compile schema");
        let report = Report::new(
            "20261211120000-1-0".to_string(),
            "2026-12-11T12:00:00Z".to_string(),
            RunStatus::Failed,
            InputRef {
                path: "missing.mp4".to_string(),
                media_id: None,
                kind: InputKind::Video,
                size_bytes: 0,
            },
            Vec::new(),
        );
        let value = serde_json::to_value(&report).expect("serialize");
        if let Err(error) = validator.validate(&value) {
            panic!("report does not match published schema: {error}");
        }
    }

    #[test]
    fn finding_helpers_fill_coordinates() {
        let finding = Finding::new(Severity::Warning, "test", "message")
            .with_interval(10, 20)
            .with_frame(3)
            .with_evidence("frame-3.jpg");
        assert_eq!(finding.start_ms, Some(10));
        assert_eq!(finding.end_ms, Some(20));
        assert_eq!(finding.frame_index, Some(3));
        assert_eq!(finding.evidence.as_deref(), Some("frame-3.jpg"));
        assert_eq!(Severity::Critical.as_str(), "critical");
        assert_eq!(json!(RunStatus::Complete.as_str()), "complete");
    }
}
