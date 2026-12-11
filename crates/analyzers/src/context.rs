//! Cooperative cancellation, progress events and per-run paths.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Cloneable cancellation flag shared with an analyzer.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// A fresh, un-cancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation. Idempotent.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Whether cancellation has been requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// One progress observation from a running analyzer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressEvent {
    /// Analyzer id.
    pub analyzer: String,
    /// Coarse stage label (for example `hashing`).
    pub stage: String,
    /// Units completed so far.
    pub current: u64,
    /// Total units, or `0` when unknown.
    pub total: u64,
    /// Optional human-readable detail.
    pub message: Option<String>,
}

impl ProgressEvent {
    /// Percentage in `0..=100`, or `None` when the total is unknown.
    #[must_use]
    pub fn percent(&self) -> Option<u64> {
        (self.total > 0).then(|| (self.current.saturating_mul(100) / self.total).min(100))
    }
}

/// Progress sink. Shared by reference with analyzers.
pub type ProgressSink = Arc<dyn Fn(&ProgressEvent) + Send + Sync>;

/// Execution context handed to every analyzer.
pub struct RunContext {
    cancel: CancellationToken,
    report_id: String,
    evidence_dir: PathBuf,
    progress: ProgressSink,
}

impl std::fmt::Debug for RunContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunContext")
            .field("cancelled", &self.cancel.is_cancelled())
            .field("report_id", &self.report_id)
            .field("evidence_dir", &self.evidence_dir)
            .finish_non_exhaustive()
    }
}

impl RunContext {
    /// Build a context for one report.
    #[must_use]
    pub fn new(
        report_id: impl Into<String>,
        evidence_dir: impl Into<PathBuf>,
        cancel: CancellationToken,
        progress: ProgressSink,
    ) -> Self {
        Self {
            cancel,
            report_id: report_id.into(),
            evidence_dir: evidence_dir.into(),
            progress,
        }
    }

    /// Context with no cancellation and a no-op progress sink (tests, API use).
    #[must_use]
    pub fn detached(report_id: impl Into<String>, evidence_dir: impl Into<PathBuf>) -> Self {
        Self::new(
            report_id,
            evidence_dir,
            CancellationToken::new(),
            Arc::new(|_: &ProgressEvent| {}),
        )
    }

    /// Whether cancellation has been requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// The shared cancellation token.
    #[must_use]
    pub fn cancellation(&self) -> &CancellationToken {
        &self.cancel
    }

    /// Report id (also the storage file stem).
    #[must_use]
    pub fn report_id(&self) -> &str {
        &self.report_id
    }

    /// Directory where analyzers may write evidence (thumbnails, heatmaps).
    #[must_use]
    pub fn evidence_dir(&self) -> &Path {
        &self.evidence_dir
    }

    /// Emit a progress observation.
    pub fn report_progress(&self, analyzer: &str, stage: &str, current: u64, total: u64) {
        (self.progress)(&ProgressEvent {
            analyzer: analyzer.to_string(),
            stage: stage.to_string(),
            current,
            total,
            message: None,
        });
    }

    /// Emit a progress observation with detail.
    pub fn report_progress_with_message(
        &self,
        analyzer: &str,
        stage: &str,
        current: u64,
        total: u64,
        message: impl Into<String>,
    ) {
        (self.progress)(&ProgressEvent {
            analyzer: analyzer.to_string(),
            stage: stage.to_string(),
            current,
            total,
            message: Some(message.into()),
        });
    }

    /// Return [`crate::AnalyzerError::Cancelled`] if cancellation was requested.
    pub fn check_cancelled(&self) -> crate::error::Result<()> {
        if self.is_cancelled() {
            Err(crate::error::AnalyzerError::Cancelled)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn cancellation_is_shared() {
        let token = CancellationToken::new();
        let clone = token.clone();
        assert!(!clone.is_cancelled());
        token.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn progress_reaches_the_sink() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink: ProgressSink = {
            let seen = Arc::clone(&seen);
            Arc::new(move |event: &ProgressEvent| {
                seen.lock().expect("lock").push(event.clone());
            })
        };
        let ctx = RunContext::new("r1", "evidence", CancellationToken::new(), sink);
        ctx.report_progress("demo", "reading", 5, 10);
        let events = seen.lock().expect("lock");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].percent(), Some(50));
    }

    #[test]
    fn check_cancelled_returns_the_cancelled_variant() {
        let ctx = RunContext::detached("r1", "evidence");
        assert!(ctx.check_cancelled().is_ok());
        ctx.cancellation().cancel();
        assert!(matches!(
            ctx.check_cancelled(),
            Err(crate::error::AnalyzerError::Cancelled)
        ));
    }
}
