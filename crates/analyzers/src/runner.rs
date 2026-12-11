//! Run orchestration: selection, validation, execution, storage.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use serde_json::{json, Value};

use crate::context::{CancellationToken, ProgressEvent, ProgressSink, RunContext};
use crate::error::{AnalyzerError, Result};
use crate::inputs::AnalyzerInput;
use crate::params;
use crate::registry::{kinds_accept, Analyzer, Registry};
use crate::report::{AnalyzerReport, AnalyzerStatus, InputKind, Report, RunStatus, Summary};
use crate::store::{new_report_id, now_rfc3339, FileReportStore};

/// Caller-controlled knobs for one run.
pub struct RunOptions {
    /// Explicit analyzer ids; empty means every analyzer accepting the input.
    pub analyzer_ids: Vec<String>,
    /// Per-analyzer parameter objects keyed by analyzer id.
    pub params: BTreeMap<String, Value>,
    /// Cooperative cancellation flag.
    pub cancel: CancellationToken,
    /// Progress sink (the CLI prints to stderr).
    pub progress: ProgressSink,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            analyzer_ids: Vec::new(),
            params: BTreeMap::new(),
            cancel: CancellationToken::new(),
            progress: Arc::new(|_: &ProgressEvent| {}),
        }
    }
}

impl std::fmt::Debug for RunOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunOptions")
            .field("analyzer_ids", &self.analyzer_ids)
            .field("params", &self.params.keys().collect::<Vec<_>>())
            .field("cancelled", &self.cancel.is_cancelled())
            .finish_non_exhaustive()
    }
}

/// Select, run and store analyzers for one input.
///
/// Analyzer failures are captured in the report; only selection, storage and
/// unexpected framework errors abort the call.
pub fn run(
    registry: &Registry,
    input: &AnalyzerInput,
    options: RunOptions,
    store: &FileReportStore,
) -> Result<Report> {
    for id in options.params.keys() {
        if registry.get(id).is_none() {
            return Err(AnalyzerError::UnknownAnalyzer(id.clone()));
        }
    }

    let selected = select(registry, input.kind, &options.analyzer_ids)?;
    let created_at = now_rfc3339();
    let report_id = new_report_id(&created_at);
    let evidence_dir = store.evidence_dir(&report_id);
    std::fs::create_dir_all(&evidence_dir)?;
    let ctx = RunContext::new(
        &report_id,
        &evidence_dir,
        options.cancel.clone(),
        Arc::clone(&options.progress),
    );

    let mut reports = Vec::with_capacity(selected.len());
    for analyzer in selected {
        if options.cancel.is_cancelled() {
            reports.push(placeholder(
                analyzer,
                AnalyzerStatus::Skipped,
                "skipped (cancelled)",
            ));
            continue;
        }
        reports.push(run_one(analyzer, input, &options, &ctx));
    }

    let summary = Summary::from_reports(&reports);
    let cancelled = options.cancel.is_cancelled()
        || reports
            .iter()
            .any(|report| report.status == AnalyzerStatus::Cancelled);
    let status = if cancelled {
        RunStatus::Cancelled
    } else if summary.analyzers_completed == 0 && summary.analyzers_failed > 0 {
        RunStatus::Failed
    } else if summary.analyzers_failed > 0 {
        RunStatus::Partial
    } else {
        RunStatus::Complete
    };

    let mut report = Report::new(report_id, created_at, status, input.to_ref(), reports);
    if cancelled {
        report.message = Some("cancellation requested; partial results were saved".to_string());
    }
    store.save(&report)?;
    Ok(report)
}

fn select<'a>(
    registry: &'a Registry,
    kind: InputKind,
    requested: &[String],
) -> Result<Vec<&'a dyn Analyzer>> {
    if requested.is_empty() {
        let accepted = registry.accepting(kind);
        if accepted.is_empty() {
            return Err(AnalyzerError::UnsupportedInputKind(kind));
        }
        return Ok(accepted);
    }

    let mut seen = BTreeSet::new();
    let mut selected = Vec::with_capacity(requested.len());
    for id in requested {
        let analyzer = registry
            .get(id)
            .ok_or_else(|| AnalyzerError::UnknownAnalyzer(id.clone()))?;
        if !kinds_accept(analyzer.inputs(), kind) {
            return Err(AnalyzerError::UnsupportedInput {
                analyzer: id.clone(),
                kind,
            });
        }
        if seen.insert(analyzer.id()) {
            selected.push(analyzer);
        }
    }
    Ok(selected)
}

fn run_one(
    analyzer: &dyn Analyzer,
    input: &AnalyzerInput,
    options: &RunOptions,
    ctx: &RunContext,
) -> AnalyzerReport {
    let supplied = options
        .params
        .get(analyzer.id())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let effective = params::merge_defaults(&analyzer.default_params(), &supplied);

    if let Err(error) =
        params::validate_params(analyzer.id(), &analyzer.params_schema(), &effective)
    {
        return AnalyzerReport {
            id: analyzer.id().to_string(),
            version: analyzer.version().to_string(),
            status: AnalyzerStatus::Failed,
            duration_ms: 0,
            params: effective,
            summary: "parameters rejected".to_string(),
            findings: Vec::new(),
            metrics: BTreeMap::new(),
            error: Some(error.to_string()),
        };
    }

    let started = Instant::now();
    let result = analyzer.run(input, &effective, ctx);
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    match result {
        Ok(outcome) => {
            let summary = if outcome.summary.is_empty() {
                "completed".to_string()
            } else {
                outcome.summary
            };
            AnalyzerReport {
                id: analyzer.id().to_string(),
                version: analyzer.version().to_string(),
                status: AnalyzerStatus::Completed,
                duration_ms,
                params: effective,
                summary,
                findings: outcome.findings,
                metrics: outcome.metrics,
                error: None,
            }
        }
        Err(AnalyzerError::Cancelled) => AnalyzerReport {
            id: analyzer.id().to_string(),
            version: analyzer.version().to_string(),
            status: AnalyzerStatus::Cancelled,
            duration_ms,
            params: effective,
            summary: "cancelled".to_string(),
            findings: Vec::new(),
            metrics: BTreeMap::new(),
            error: Some("analysis cancelled".to_string()),
        },
        Err(error) => AnalyzerReport {
            id: analyzer.id().to_string(),
            version: analyzer.version().to_string(),
            status: AnalyzerStatus::Failed,
            duration_ms,
            params: effective,
            summary: "failed".to_string(),
            findings: Vec::new(),
            metrics: BTreeMap::new(),
            error: Some(error.to_string()),
        },
    }
}

fn placeholder(analyzer: &dyn Analyzer, status: AnalyzerStatus, summary: &str) -> AnalyzerReport {
    AnalyzerReport {
        id: analyzer.id().to_string(),
        version: analyzer.version().to_string(),
        status,
        duration_ms: 0,
        params: analyzer.default_params(),
        summary: summary.to_string(),
        findings: Vec::new(),
        metrics: BTreeMap::new(),
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::RunContext;
    use crate::report::{AnalyzerOutcome, Finding, Severity};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct Failing;

    impl Analyzer for Failing {
        fn id(&self) -> &'static str {
            "always_fails"
        }

        fn description(&self) -> &'static str {
            "test analyzer that fails"
        }

        fn inputs(&self) -> &'static [InputKind] {
            &[InputKind::Any]
        }

        fn params_schema(&self) -> Value {
            json!({"type": "object"})
        }

        fn run(
            &self,
            _input: &AnalyzerInput,
            _params: &Value,
            _ctx: &RunContext,
        ) -> Result<AnalyzerOutcome> {
            Err(AnalyzerError::Message("intentional failure".to_string()))
        }
    }

    struct Counting {
        runs: Arc<AtomicUsize>,
    }

    impl Analyzer for Counting {
        fn id(&self) -> &'static str {
            "counting"
        }

        fn description(&self) -> &'static str {
            "test analyzer that counts invocations"
        }

        fn inputs(&self) -> &'static [InputKind] {
            &[InputKind::Any]
        }

        fn params_schema(&self) -> Value {
            json!({
                "type": "object",
                "properties": {"warn": {"type": "boolean"}},
                "additionalProperties": false
            })
        }

        fn default_params(&self) -> Value {
            json!({"warn": false})
        }

        fn run(
            &self,
            _input: &AnalyzerInput,
            params: &Value,
            _ctx: &RunContext,
        ) -> Result<AnalyzerOutcome> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            let mut outcome = AnalyzerOutcome::with_summary("counted");
            outcome.insert_metric("warn", params.get("warn").cloned().unwrap_or_default());
            if params.get("warn") == Some(&json!(true)) {
                outcome.findings.push(Finding::new(
                    Severity::Warning,
                    "warn_requested",
                    "warn was requested",
                ));
            }
            Ok(outcome)
        }
    }

    struct Mismatch;

    impl Analyzer for Mismatch {
        fn id(&self) -> &'static str {
            "image_only"
        }

        fn description(&self) -> &'static str {
            "test analyzer that only accepts images"
        }

        fn inputs(&self) -> &'static [InputKind] {
            &[InputKind::Image]
        }

        fn params_schema(&self) -> Value {
            json!({"type": "object"})
        }

        fn run(
            &self,
            _input: &AnalyzerInput,
            _params: &Value,
            _ctx: &RunContext,
        ) -> Result<AnalyzerOutcome> {
            Ok(AnalyzerOutcome::with_summary("image"))
        }
    }

    fn registry() -> Registry {
        let mut registry = Registry::with_builtins();
        registry.register(Failing);
        registry
    }

    fn input() -> (tempfile::TempDir, AnalyzerInput) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sample.bin");
        std::fs::write(&path, b"abcdef").expect("write");
        let input = AnalyzerInput::from_file(&path).expect("input");
        (dir, input)
    }

    #[test]
    fn runs_default_and_explicit_analyzers_and_stores() {
        let (dir, input) = input();
        let store = FileReportStore::new(dir.path().join("reports"));
        let report = run(&registry(), &input, RunOptions::default(), &store).expect("run");
        assert_eq!(report.analyzers.len(), 2);
        assert_eq!(report.summary.analyzers_completed, 1);
        assert_eq!(report.summary.analyzers_failed, 1);
        assert_eq!(report.status, RunStatus::Partial);
        assert!(store.json_path(&report.id).is_file());
        assert_eq!(store.load(&report.id).expect("load").id, report.id);

        let only = RunOptions {
            analyzer_ids: vec!["file_checksum".to_string()],
            ..RunOptions::default()
        };
        let report = run(&registry(), &input, only, &store).expect("run");
        assert_eq!(report.status, RunStatus::Complete);
        assert_eq!(report.analyzers.len(), 1);
    }

    #[test]
    fn unknown_and_mismatched_analyzers_are_rejected() {
        let (dir, input) = input();
        let store = FileReportStore::new(dir.path());
        let err = run(
            &registry(),
            &input,
            RunOptions {
                analyzer_ids: vec!["nope".to_string()],
                ..RunOptions::default()
            },
            &store,
        )
        .expect_err("unknown");
        assert!(matches!(err, AnalyzerError::UnknownAnalyzer(_)));

        let mut registry = Registry::with_builtins();
        registry.register(Mismatch);
        let err = run(
            &registry,
            &input,
            RunOptions {
                analyzer_ids: vec!["image_only".to_string()],
                ..RunOptions::default()
            },
            &store,
        )
        .expect_err("kind mismatch");
        assert!(matches!(err, AnalyzerError::UnsupportedInput { .. }));

        let mut registry = Registry::with_builtins();
        registry.register(Counting {
            runs: Arc::new(AtomicUsize::new(0)),
        });
        let err = run(
            &registry,
            &input,
            RunOptions {
                analyzer_ids: vec!["counting".to_string()],
                params: BTreeMap::from([("typo".to_string(), json!({}))]),
                ..RunOptions::default()
            },
            &store,
        )
        .expect_err("parameter for unknown analyzer");
        assert!(matches!(err, AnalyzerError::UnknownAnalyzer(_)));
    }

    #[test]
    fn cancellation_skips_analyzers_and_still_stores_partial_report() {
        let (dir, input) = input();
        let store = FileReportStore::new(dir.path().join("reports"));
        let options = RunOptions {
            cancel: {
                let token = CancellationToken::new();
                token.cancel();
                token
            },
            ..RunOptions::default()
        };
        let report = run(&registry(), &input, options, &store).expect("run");
        assert_eq!(report.status, RunStatus::Cancelled);
        assert_eq!(report.summary.analyzers_skipped, 2);
        assert!(report.message.is_some());
        assert!(store.json_path(&report.id).is_file());
    }

    #[test]
    fn validated_params_default_and_override() {
        let (dir, input) = input();
        let store = FileReportStore::new(dir.path());
        let mut registry = Registry::with_builtins();
        registry.register(Counting {
            runs: Arc::new(AtomicUsize::new(0)),
        });
        let options = RunOptions {
            analyzer_ids: vec!["counting".to_string()],
            params: BTreeMap::from([("counting".to_string(), json!({"warn": true}))]),
            ..RunOptions::default()
        };
        let report = run(&registry, &input, options, &store).expect("run");
        assert_eq!(report.summary.findings.warning, 1);
        assert_eq!(report.analyzers[0].params, json!({"warn": true}));
    }

    #[test]
    fn invalid_params_fail_only_that_analyzer() {
        let (dir, input) = input();
        let store = FileReportStore::new(dir.path());
        let mut registry = Registry::with_builtins();
        registry.register(Counting {
            runs: Arc::new(AtomicUsize::new(0)),
        });
        let options = RunOptions {
            analyzer_ids: vec!["file_checksum".to_string(), "counting".to_string()],
            params: BTreeMap::from([("file_checksum".to_string(), json!({"chunk_size": 1}))]),
            ..RunOptions::default()
        };
        let report = run(&registry, &input, options, &store).expect("run");
        assert_eq!(report.status, RunStatus::Partial);
        assert_eq!(report.analyzers[0].status, AnalyzerStatus::Failed);
        assert_eq!(report.analyzers[1].status, AnalyzerStatus::Completed);
    }
}
