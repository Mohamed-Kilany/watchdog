//! `file_checksum`: byte size and SHA-256 for any input.

use std::io::Read;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::context::RunContext;
use crate::error::Result;
use crate::inputs::AnalyzerInput;
use crate::registry::Analyzer;
use crate::report::{AnalyzerOutcome, InputKind};

/// Default read chunk (256 KiB).
pub const DEFAULT_CHUNK_SIZE: usize = 256 * 1024;

/// Maximum accepted chunk size (1 MiB).
pub const MAX_CHUNK_SIZE: usize = 1024 * 1024;

/// Streams the input once and reports size and SHA-256.
///
/// This is the framework's reference analyzer: it exercises cancellation,
/// progress events, metrics and the report pipeline without depending on
/// ffmpeg or an image codec.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileChecksum;

impl Analyzer for FileChecksum {
    fn id(&self) -> &'static str {
        "file_checksum"
    }

    fn description(&self) -> &'static str {
        "Streams any file and reports its byte size and SHA-256 digest."
    }

    fn inputs(&self) -> &'static [InputKind] {
        &[InputKind::Any]
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "chunk_size": {
                    "type": "integer",
                    "minimum": 4096,
                    "maximum": MAX_CHUNK_SIZE,
                    "default": DEFAULT_CHUNK_SIZE,
                    "description": "Read size in bytes; larger chunks reduce progress frequency."
                }
            },
            "additionalProperties": false
        })
    }

    fn default_params(&self) -> Value {
        json!({ "chunk_size": DEFAULT_CHUNK_SIZE })
    }

    fn run(
        &self,
        input: &AnalyzerInput,
        params: &Value,
        ctx: &RunContext,
    ) -> Result<AnalyzerOutcome> {
        ctx.check_cancelled()?;

        let chunk_size = params
            .get("chunk_size")
            .and_then(Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
            .unwrap_or(DEFAULT_CHUNK_SIZE)
            .clamp(4096, MAX_CHUNK_SIZE);

        let mut file = std::fs::File::open(&input.path)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; chunk_size];
        let mut read_total: u64 = 0;
        let total = input.size_bytes;

        ctx.report_progress(self.id(), "hashing", 0, total);
        loop {
            ctx.check_cancelled()?;
            let read = file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            read_total += read as u64;
            ctx.report_progress(self.id(), "hashing", read_total, total);
        }

        let digest = hex::encode(hasher.finalize());
        let mut outcome =
            AnalyzerOutcome::with_summary(format!("SHA-256 {digest} over {read_total} bytes"));
        outcome.insert_metric("size_bytes", read_total);
        outcome.insert_metric("sha256", digest.clone());
        outcome.insert_metric("chunk_size", json!(chunk_size));
        if read_total != total {
            outcome.findings.push(crate::report::Finding::new(
                crate::report::Severity::Warning,
                "size_changed",
                format!("file changed during analysis: expected {total} bytes, read {read_total}"),
            ));
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{CancellationToken, ProgressEvent, ProgressSink, RunContext};
    use crate::error::AnalyzerError;
    use std::sync::{Arc, Mutex};

    fn hash_of(bytes: &[u8]) -> (AnalyzerOutcome, Vec<u64>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sample.bin");
        std::fs::write(&path, bytes).expect("write");
        let input = AnalyzerInput::from_file(&path).expect("input");
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink: ProgressSink = {
            let events = Arc::clone(&events);
            Arc::new(move |event: &crate::context::ProgressEvent| {
                events.lock().expect("lock").push(event.current);
            })
        };
        let ctx = RunContext::new("r", dir.path(), CancellationToken::new(), sink);
        let outcome = FileChecksum
            .run(&input, &FileChecksum.default_params(), &ctx)
            .expect("run");
        let observed = events.lock().expect("lock").clone();
        (outcome, observed)
    }

    #[test]
    fn hashes_known_content_and_reports_progress() {
        let (outcome, progress) = hash_of(b"abcdef");
        assert_eq!(
            outcome.metrics.get("sha256").and_then(Value::as_str),
            Some("bef57ec7f53a6d40beb640a780a639c83bc29ac8a9816f1fc6c5c6dcd93c4721")
        );
        assert_eq!(outcome.metrics.get("size_bytes"), Some(&json!(6)));
        assert_eq!(progress.last().copied(), Some(6));
    }

    #[test]
    fn cancellation_before_the_first_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sample.bin");
        std::fs::write(&path, b"payload").expect("write");
        let input = AnalyzerInput::from_file(&path).expect("input");
        let token = CancellationToken::new();
        token.cancel();
        let ctx = RunContext::new("r", dir.path(), token, Arc::new(|_: &ProgressEvent| {}));
        let err = FileChecksum
            .run(&input, &FileChecksum.default_params(), &ctx)
            .expect_err("cancelled");
        assert!(matches!(err, AnalyzerError::Cancelled));
    }

    #[test]
    fn analyzer_metadata_is_stable() {
        assert_eq!(FileChecksum.id(), "file_checksum");
        assert_eq!(FileChecksum.inputs(), &[InputKind::Any]);
        assert!(!FileChecksum.description().is_empty());
        assert!(FileChecksum.params_schema().is_object());
    }
}
