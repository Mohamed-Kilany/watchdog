//! Analyzer errors.
//!
//! The host maps these onto the published [`watchdog_core::ErrorCode`] values;
//! the analyzer crate itself stays independent of the host error envelope.

use crate::report::InputKind;

/// Result type used across the analyzer engine.
pub type Result<T> = std::result::Result<T, AnalyzerError>;

/// Everything that can go wrong while selecting, validating or running an analyzer.
#[derive(Debug, thiserror::Error)]
pub enum AnalyzerError {
    /// The analyzer id is not registered.
    #[error("unknown analyzer '{0}'")]
    UnknownAnalyzer(String),
    /// The analyzer does not accept the supplied input kind.
    #[error("analyzer '{analyzer}' does not accept {kind} input")]
    UnsupportedInput {
        /// Analyzer id.
        analyzer: String,
        /// Input kind that was supplied.
        kind: InputKind,
    },
    /// No registered analyzer accepts the supplied input kind.
    #[error("no analyzer accepts {0} input")]
    UnsupportedInputKind(InputKind),
    /// The input path does not exist or is not a regular file.
    #[error("input file not found: {0}")]
    InputNotFound(String),
    /// The supplied parameters failed the analyzer's JSON schema.
    #[error("invalid parameters for '{analyzer}': {message}")]
    InvalidParams {
        /// Analyzer id.
        analyzer: String,
        /// Concatenated validation errors.
        message: String,
    },
    /// An analyzer parameter schema is malformed.
    #[error("analyzer '{analyzer}' has an invalid parameter schema: {message}")]
    InvalidSchema {
        /// Analyzer id.
        analyzer: String,
        /// Schema compiler error.
        message: String,
    },
    /// The run was cancelled cooperatively.
    #[error("analysis cancelled")]
    Cancelled,
    /// A stored report id is malformed.
    #[error("invalid report id '{0}'")]
    InvalidReportId(String),
    /// No stored report has this id.
    #[error("report not found: {0}")]
    ReportNotFound(String),
    /// Filesystem failure.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// Report or parameter JSON (de)serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// The analyzer failed for a domain-specific reason.
    #[error("{0}")]
    Message(String),
}
