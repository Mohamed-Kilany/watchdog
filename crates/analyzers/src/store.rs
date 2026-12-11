//! Filesystem report storage (`<data_dir>/reports`).
//!
//! Layout:
//!
//! ```text
//! reports/<id>.json              canonical machine-readable report
//! reports/<id>.html              rendered report
//! reports/<id>/evidence/...      thumbnails, heatmaps, other evidence
//! ```
//!
//! The store writes JSON atomically and never overwrites a different report:
//! ids embed the creation second, the process id and a per-process sequence.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::error::{AnalyzerError, Result};
use crate::html;
use crate::report::{Report, RunStatus};

/// Paths written for one report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportPaths {
    /// JSON report path.
    pub json: PathBuf,
    /// HTML report path.
    pub html: PathBuf,
    /// Evidence directory.
    pub evidence: PathBuf,
}

/// Lightweight listing entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredReport {
    /// Report id.
    pub id: String,
    /// Creation time (RFC 3339 UTC).
    pub created_at: String,
    /// Overall status.
    pub status: RunStatus,
    /// Input path as recorded.
    pub input: String,
    /// Number of analyzers in the report.
    pub analyzers: usize,
    /// Total findings across severities.
    pub findings: usize,
}

/// Current UTC time as RFC 3339.
#[must_use]
pub fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
}

/// Generate a unique, path-safe report id from the creation timestamp.
#[must_use]
pub fn new_report_id(created_at: &str) -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let stamp: String = created_at
        .chars()
        .filter(|c| c.is_ascii_digit())
        .take(14)
        .collect();
    format!("{stamp}-{}-{sequence}", std::process::id())
}

/// File-backed report store.
#[derive(Debug, Clone)]
pub struct FileReportStore {
    root: PathBuf,
}

impl FileReportStore {
    /// Store rooted at `root` (normally `DataPaths::reports`).
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Create the storage directory if needed.
    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(&self.root)?;
        Ok(())
    }

    /// Path of the JSON report.
    #[must_use]
    pub fn json_path(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }

    /// Path of the HTML report.
    #[must_use]
    pub fn html_path(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.html"))
    }

    /// Evidence directory for a report.
    #[must_use]
    pub fn evidence_dir(&self, id: &str) -> PathBuf {
        self.root.join(id).join("evidence")
    }

    /// Persist the JSON and HTML forms. Returns all written paths.
    pub fn save(&self, report: &Report) -> Result<ReportPaths> {
        validate_id(&report.id)?;
        self.ensure()?;
        let evidence = self.evidence_dir(&report.id);
        std::fs::create_dir_all(&evidence)?;

        let json_path = self.json_path(&report.id);
        let html_path = self.html_path(&report.id);
        write_atomic(&json_path, &serde_json::to_vec_pretty(report)?)?;
        write_atomic(&html_path, html::render(report).as_bytes())?;
        Ok(ReportPaths {
            json: json_path,
            html: html_path,
            evidence,
        })
    }

    /// Load a report by id.
    pub fn load(&self, id: &str) -> Result<Report> {
        validate_id(id)?;
        let path = self.json_path(id);
        if !path.is_file() {
            return Err(AnalyzerError::ReportNotFound(id.to_string()));
        }
        let bytes = std::fs::read(&path)?;
        let report: Report = serde_json::from_slice(&bytes)?;
        if report.id != id {
            return Err(AnalyzerError::ReportNotFound(id.to_string()));
        }
        Ok(report)
    }

    /// List stored reports, newest first.
    pub fn list(&self) -> Result<Vec<StoredReport>> {
        if !self.root.is_dir() {
            return Ok(Vec::new());
        }
        let mut reports = Vec::new();
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            match self.load(id) {
                Ok(report) => reports.push(StoredReport {
                    id: report.id.clone(),
                    created_at: report.created_at.clone(),
                    status: report.status,
                    input: report.input.path.clone(),
                    analyzers: report.analyzers.len(),
                    findings: report.finding_count(),
                }),
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "skipping unreadable report");
                }
            }
        }
        reports.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(reports)
    }
}

fn validate_id(id: &str) -> Result<()> {
    let valid = !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    if valid {
        Ok(())
    } else {
        Err(AnalyzerError::InvalidReportId(id.to_string()))
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("tmp");
    let tmp = path.with_extension(format!("{extension}.{}.tmp", std::process::id()));
    let write = std::fs::write(&tmp, bytes).and_then(|()| {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        std::fs::rename(&tmp, path)
    });
    if write.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    write?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::{
        AnalyzerReport, AnalyzerStatus, InputKind, InputRef, Report, RunStatus, Summary,
    };
    use serde_json::json;

    fn sample_report(id: &str) -> Report {
        let input = InputRef {
            path: "clip.mp4".to_string(),
            media_id: None,
            kind: InputKind::Video,
            size_bytes: 12,
        };
        let analyzer = AnalyzerReport {
            id: "file_checksum".to_string(),
            version: "0.1.0".to_string(),
            status: AnalyzerStatus::Completed,
            duration_ms: 3,
            params: json!({}),
            summary: "done".to_string(),
            findings: Vec::new(),
            metrics: std::collections::BTreeMap::new(),
            error: None,
        };
        Report::new(
            id.to_string(),
            "2026-12-11T12:00:00Z".to_string(),
            RunStatus::Complete,
            input,
            vec![analyzer],
        )
    }

    #[test]
    fn save_load_list_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FileReportStore::new(dir.path().join("reports"));
        let report = sample_report("20261211120000-1-0");
        let paths = store.save(&report).expect("save");
        assert!(paths.json.is_file());
        assert!(paths.html.is_file());
        assert!(paths.evidence.is_dir());

        let loaded = store.load(&report.id).expect("load");
        assert_eq!(loaded, report);
        assert_eq!(loaded.summary, Summary::from_reports(&loaded.analyzers));

        let listed = store.list().expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, report.id);
        assert_eq!(listed[0].findings, 0);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FileReportStore::new(dir.path());
        for id in ["", "../escape", "a/b", "x y", "abcd.efgh"] {
            let err = store.load(id).expect_err("must reject");
            assert!(matches!(err, AnalyzerError::InvalidReportId(_)), "{id}");
        }
        let mut report = sample_report("ok-id_1");
        report.id = "../escape".to_string();
        assert!(matches!(
            store.save(&report),
            Err(AnalyzerError::InvalidReportId(_))
        ));
    }

    #[test]
    fn missing_reports_and_bad_files_are_handled() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FileReportStore::new(dir.path());
        assert!(matches!(
            store.load("20261211120000-1-0"),
            Err(AnalyzerError::ReportNotFound(_))
        ));
        assert!(store.list().expect("list").is_empty());

        std::fs::write(store.json_path("broken"), b"not json").expect("write");
        assert!(store.list().expect("list").is_empty());
    }

    #[test]
    fn ids_are_unique_and_safe() {
        let stamp = "2026-12-11T12:34:56Z";
        let first = new_report_id(stamp);
        let second = new_report_id(stamp);
        assert_ne!(first, second);
        assert!(first.starts_with("20261211123456-"));
        assert!(first
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        assert!(now_rfc3339().contains('T'));
    }
}
