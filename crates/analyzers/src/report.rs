//! Versioned report model (`watchdog.report.v1`).
//!
//! The JSON field names and enum values in this module are the published
//! contract; see `docs/report-schema.json` and `docs/analysis.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stable schema identifier for every stored report.
pub const REPORT_SCHEMA: &str = "watchdog.report.v1";

/// Integer schema version for [`REPORT_SCHEMA`].
pub const REPORT_VERSION: u32 = 1;

/// Overall result of one analysis run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// Every selected analyzer completed.
    Complete,
    /// At least one analyzer completed and at least one failed.
    Partial,
    /// The run stopped because cancellation was requested.
    Cancelled,
    /// Every selected analyzer failed before producing a result.
    Failed,
}

impl RunStatus {
    /// Stable string form, identical to the serialized representation.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }
}

/// Result of a single analyzer inside a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalyzerStatus {
    /// The analyzer finished and produced a result.
    Completed,
    /// The analyzer returned an error.
    Failed,
    /// The analyzer observed cancellation.
    Cancelled,
    /// The analyzer was selected but did not run because the run stopped.
    Skipped,
}

impl AnalyzerStatus {
    /// Stable string form, identical to the serialized representation.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
        }
    }
}

/// Finding severity. Ordered from least to most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Informational observation, not a defect.
    Info,
    /// A quality problem worth reviewing.
    Warning,
    /// A hard failure that should fail a rollup rule.
    Critical,
}

impl Severity {
    /// Stable string form, identical to the serialized representation.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

/// Kind of input an analyzer can consume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    /// A still image (JPEG, PNG, WebP, ...).
    Image,
    /// A video container (MP4, MKV, WebM, ...).
    Video,
    /// An audio file.
    Audio,
    /// An ordered image sequence (burst directory).
    Sequence,
    /// Anything byte-for-byte readable (checksums, metadata).
    Any,
}

impl InputKind {
    /// Stable string form, identical to the serialized representation.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Sequence => "sequence",
            Self::Any => "any",
        }
    }
}

impl std::fmt::Display for InputKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Input the analyzers were run against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputRef {
    /// Path as supplied by the caller.
    pub path: String,
    /// Library media id when the input came from the media store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_id: Option<String>,
    /// Detected input kind.
    pub kind: InputKind,
    /// Size in bytes at the time the report started.
    pub size_bytes: u64,
}

/// One finding emitted by an analyzer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Severity.
    pub severity: Severity,
    /// Stable rule or detection code (analyzer-defined).
    pub code: String,
    /// Human-readable message.
    pub message: String,
    /// Start offset in milliseconds for time-based findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<u64>,
    /// End offset in milliseconds for time-based findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    /// Frame index for still or sequence findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_index: Option<u64>,
    /// Relative evidence path under the report's evidence directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

impl Finding {
    /// A finding without time or frame coordinates.
    #[must_use]
    pub fn new(severity: Severity, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity,
            code: code.into(),
            message: message.into(),
            start_ms: None,
            end_ms: None,
            frame_index: None,
            evidence: None,
        }
    }

    /// Attach a millisecond interval.
    #[must_use]
    pub fn with_interval(mut self, start_ms: u64, end_ms: u64) -> Self {
        self.start_ms = Some(start_ms);
        self.end_ms = Some(end_ms);
        self
    }

    /// Attach a frame index.
    #[must_use]
    pub fn with_frame(mut self, frame_index: u64) -> Self {
        self.frame_index = Some(frame_index);
        self
    }

    /// Attach an evidence path relative to the report's evidence directory.
    #[must_use]
    pub fn with_evidence(mut self, evidence: impl Into<String>) -> Self {
        self.evidence = Some(evidence.into());
        self
    }
}

/// Successful analyzer output. The runner wraps it into [`AnalyzerReport`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnalyzerOutcome {
    /// One-line summary for the report.
    pub summary: String,
    /// Findings, if any.
    pub findings: Vec<Finding>,
    /// Numeric or structured metrics.
    pub metrics: BTreeMap<String, Value>,
}

impl AnalyzerOutcome {
    /// Outcome with only a summary.
    #[must_use]
    pub fn with_summary(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            findings: Vec::new(),
            metrics: BTreeMap::new(),
        }
    }

    /// Insert a metric.
    pub fn insert_metric(&mut self, key: impl Into<String>, value: impl Into<Value>) {
        self.metrics.insert(key.into(), value.into());
    }
}

/// Per-analyzer result embedded in a report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzerReport {
    /// Analyzer id.
    pub id: String,
    /// Analyzer (crate) version.
    pub version: String,
    /// Outcome status.
    pub status: AnalyzerStatus,
    /// Wall-clock runtime in milliseconds.
    pub duration_ms: u64,
    /// Effective, validated parameters.
    pub params: Value,
    /// One-line summary.
    pub summary: String,
    /// Findings, if any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Finding>,
    /// Metrics, if any.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metrics: BTreeMap<String, Value>,
    /// Error message for `failed` or `cancelled` entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Aggregated counters for a report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// Analyzers selected for this run.
    pub analyzers_total: usize,
    /// Analyzers that completed.
    pub analyzers_completed: usize,
    /// Analyzers that failed.
    pub analyzers_failed: usize,
    /// Analyzers cancelled cooperatively.
    pub analyzers_cancelled: usize,
    /// Analyzers skipped after cancellation.
    pub analyzers_skipped: usize,
    /// Finding counts by severity.
    pub findings: FindingCounts,
}

/// Finding counts by severity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingCounts {
    /// Informational findings.
    pub info: usize,
    /// Warning findings.
    pub warning: usize,
    /// Critical findings.
    pub critical: usize,
}

impl Summary {
    /// Compute the summary from the per-analyzer results.
    #[must_use]
    pub fn from_reports(reports: &[AnalyzerReport]) -> Self {
        let mut summary = Self {
            analyzers_total: reports.len(),
            ..Self::default()
        };
        for report in reports {
            match report.status {
                AnalyzerStatus::Completed => summary.analyzers_completed += 1,
                AnalyzerStatus::Failed => summary.analyzers_failed += 1,
                AnalyzerStatus::Cancelled => summary.analyzers_cancelled += 1,
                AnalyzerStatus::Skipped => summary.analyzers_skipped += 1,
            }
            for finding in &report.findings {
                match finding.severity {
                    Severity::Info => summary.findings.info += 1,
                    Severity::Warning => summary.findings.warning += 1,
                    Severity::Critical => summary.findings.critical += 1,
                }
            }
        }
        summary
    }
}

/// One stored analysis report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// Schema identifier, always [`REPORT_SCHEMA`].
    pub schema: String,
    /// Schema version, always [`REPORT_VERSION`].
    pub version: u32,
    /// Unique report id (also the file stem).
    pub id: String,
    /// Creation time as RFC 3339 UTC.
    pub created_at: String,
    /// Overall status.
    pub status: RunStatus,
    /// Input metadata.
    pub input: InputRef,
    /// Per-analyzer results in execution order.
    pub analyzers: Vec<AnalyzerReport>,
    /// Aggregated counters.
    pub summary: Summary,
    /// Optional top-level message (for example cancellation context).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Report {
    /// Build a report and compute its summary.
    #[must_use]
    pub fn new(
        id: String,
        created_at: String,
        status: RunStatus,
        input: InputRef,
        analyzers: Vec<AnalyzerReport>,
    ) -> Self {
        let summary = Summary::from_reports(&analyzers);
        Self {
            schema: REPORT_SCHEMA.to_string(),
            version: REPORT_VERSION,
            id,
            created_at,
            status,
            input,
            analyzers,
            summary,
            message: None,
        }
    }

    /// Total number of findings across all severities.
    #[must_use]
    pub fn finding_count(&self) -> usize {
        self.summary.findings.info + self.summary.findings.warning + self.summary.findings.critical
    }
}
