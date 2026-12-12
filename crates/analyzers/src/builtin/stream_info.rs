//! `stream_info`: container and stream metadata through the bundled ffprobe.
//!
//! This is the M7-T03 probe: codec, resolution, frame rate, duration, bitrate,
//! audio streams and display rotation. `watchdog analyze probe` prints the same
//! [`watchdog_media::probe::MediaProbe`] directly; this analyzer stores it as
//! report metrics so a single report carries the stream facts next to the
//! picture-quality findings that follow in M7-T04..T14.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::context::RunContext;
use crate::error::{AnalyzerError, Result};
use crate::inputs::AnalyzerInput;
use crate::registry::Analyzer;
use crate::report::{AnalyzerOutcome, Finding, InputKind, Severity};
use watchdog_media::probe::{probe, MediaProbe};

/// ffprobe-backed container and stream metadata analyzer.
///
/// The host replaces the default `PATH` lookup with the bundled ffprobe it
/// resolved through [`watchdog_media::tools`], so release builds never depend
/// on a system install.
#[derive(Debug, Clone)]
pub struct StreamInfo {
    ffprobe: PathBuf,
}

impl StreamInfo {
    /// Analyzer that looks up `ffprobe` on `PATH`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            ffprobe: PathBuf::from("ffprobe"),
        }
    }

    /// Analyzer that runs a specific ffprobe binary.
    #[must_use]
    pub fn with_ffprobe(ffprobe: impl Into<PathBuf>) -> Self {
        Self {
            ffprobe: ffprobe.into(),
        }
    }

    /// Binary this analyzer invokes.
    #[must_use]
    pub fn ffprobe(&self) -> &Path {
        &self.ffprobe
    }
}

impl Default for StreamInfo {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer for StreamInfo {
    fn id(&self) -> &'static str {
        "stream_info"
    }

    fn description(&self) -> &'static str {
        "Reads container and stream metadata with ffprobe: codec, resolution, frame rate, duration, bitrate, audio streams and display rotation."
    }

    fn inputs(&self) -> &'static [InputKind] {
        &[InputKind::Video, InputKind::Audio]
    }

    fn params_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        })
    }

    fn default_params(&self) -> Value {
        json!({})
    }

    fn run(
        &self,
        input: &AnalyzerInput,
        _params: &Value,
        _ctx: &RunContext,
    ) -> Result<AnalyzerOutcome> {
        let probe = probe(&self.ffprobe, &input.path)
            .map_err(|error| AnalyzerError::Message(error.to_string()))?;
        Ok(outcome_from_probe(&probe))
    }
}

/// Normalized probe result as analyzer summary, metrics and findings.
fn outcome_from_probe(probe: &MediaProbe) -> AnalyzerOutcome {
    let mut outcome = AnalyzerOutcome::with_summary(probe.summary());

    insert_metric(
        &mut outcome,
        "container.format_name",
        probe.format.format_name.as_deref(),
    );
    insert_metric(
        &mut outcome,
        "container.format_long_name",
        probe.format.format_long_name.as_deref(),
    );
    insert_metric(
        &mut outcome,
        "container.duration_ms",
        probe.format.duration_ms,
    );
    insert_metric(
        &mut outcome,
        "container.size_bytes",
        probe.format.size_bytes,
    );
    insert_metric(&mut outcome, "container.bit_rate", probe.format.bit_rate);

    insert_metric(
        &mut outcome,
        "video.count",
        Some(probe.video_streams.len() as u64),
    );
    for (position, video) in probe.video_streams.iter().enumerate() {
        let prefix = format!("video.{position}");
        insert_metric(&mut outcome, &format!("{prefix}.index"), Some(video.index));
        insert_metric(
            &mut outcome,
            &format!("{prefix}.codec"),
            video.codec.as_deref(),
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.profile"),
            video.profile.as_deref(),
        );
        insert_metric(&mut outcome, &format!("{prefix}.width"), video.width);
        insert_metric(&mut outcome, &format!("{prefix}.height"), video.height);
        insert_metric(
            &mut outcome,
            &format!("{prefix}.pixel_format"),
            video.pixel_format.as_deref(),
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.frame_rate"),
            video.frame_rate,
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.average_frame_rate"),
            video.average_frame_rate,
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.duration_ms"),
            video.duration_ms,
        );
        insert_metric(&mut outcome, &format!("{prefix}.bit_rate"), video.bit_rate);
        insert_metric(
            &mut outcome,
            &format!("{prefix}.frame_count"),
            video.frame_count,
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.rotation_degrees"),
            Some(video.rotation_degrees),
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.language"),
            video.language.as_deref(),
        );
    }

    insert_metric(
        &mut outcome,
        "audio.count",
        Some(probe.audio_streams.len() as u64),
    );
    for (position, audio) in probe.audio_streams.iter().enumerate() {
        let prefix = format!("audio.{position}");
        insert_metric(&mut outcome, &format!("{prefix}.index"), Some(audio.index));
        insert_metric(
            &mut outcome,
            &format!("{prefix}.codec"),
            audio.codec.as_deref(),
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.profile"),
            audio.profile.as_deref(),
        );
        insert_metric(&mut outcome, &format!("{prefix}.channels"), audio.channels);
        insert_metric(
            &mut outcome,
            &format!("{prefix}.channel_layout"),
            audio.channel_layout.as_deref(),
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.sample_rate"),
            audio.sample_rate,
        );
        insert_metric(&mut outcome, &format!("{prefix}.bit_rate"), audio.bit_rate);
        insert_metric(
            &mut outcome,
            &format!("{prefix}.duration_ms"),
            audio.duration_ms,
        );
        insert_metric(
            &mut outcome,
            &format!("{prefix}.language"),
            audio.language.as_deref(),
        );
    }

    if probe.video_streams.is_empty() && probe.audio_streams.is_empty() {
        outcome.findings.push(Finding::new(
            Severity::Warning,
            "no_streams",
            "no audio or video stream found",
        ));
    }
    if let Some(video) = probe.video_streams.first() {
        if video.rotation_degrees % 360 != 0 {
            outcome.findings.push(Finding::new(
                Severity::Info,
                "video_rotation",
                format!(
                    "video is rotated {} degrees for display ({}x{} coded)",
                    video.rotation_degrees,
                    video.width.unwrap_or(0),
                    video.height.unwrap_or(0)
                ),
            ));
        }
    }
    if probe.audio_streams.len() > 1 {
        outcome.findings.push(Finding::new(
            Severity::Info,
            "multiple_audio_streams",
            format!("{} audio streams found", probe.audio_streams.len()),
        ));
    }

    outcome
}

fn insert_metric<T: Into<Value>>(outcome: &mut AnalyzerOutcome, key: &str, value: Option<T>) {
    if let Some(value) = value {
        outcome.insert_metric(key, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::RunContext;

    /// Real ffprobe 8.1.4 output for `tests/fixtures/video/clean-4s.mp4`.
    const CLEAN_FIXTURE: &str = include_str!("../../../../tests/fixtures/probe/clean-4s.json");

    fn clean_probe() -> MediaProbe {
        MediaProbe::parse(CLEAN_FIXTURE).expect("parse fixture")
    }

    #[test]
    fn identity_and_parameters_are_stable() {
        let analyzer = StreamInfo::new();
        assert_eq!(analyzer.id(), "stream_info");
        assert_eq!(analyzer.inputs(), &[InputKind::Video, InputKind::Audio]);
        assert_eq!(analyzer.default_params(), json!({}));
        assert!(analyzer.params_schema().is_object());
        assert_eq!(analyzer.ffprobe(), Path::new("ffprobe"));
        assert_eq!(
            StreamInfo::with_ffprobe("C:/tools/ffprobe.exe").ffprobe(),
            Path::new("C:/tools/ffprobe.exe")
        );
    }

    #[test]
    fn fixture_metrics_cover_the_m7_t03_fields() {
        let outcome = outcome_from_probe(&clean_probe());

        assert!(outcome.summary.contains("h264 320x240 @ 12.00 fps"));
        assert!(outcome.summary.contains("aac 1 ch 44100 Hz"));
        assert!(outcome.summary.contains("4.00 s"));

        assert_eq!(outcome.metrics["container.duration_ms"], json!(4000));
        assert_eq!(outcome.metrics["container.size_bytes"], json!(209_568));
        assert_eq!(outcome.metrics["container.bit_rate"], json!(419_136));
        assert_eq!(outcome.metrics["video.count"], json!(1));
        assert_eq!(outcome.metrics["video.0.codec"], json!("h264"));
        assert_eq!(outcome.metrics["video.0.width"], json!(320));
        assert_eq!(outcome.metrics["video.0.height"], json!(240));
        assert_eq!(outcome.metrics["video.0.frame_rate"], json!(12.0));
        assert_eq!(outcome.metrics["video.0.rotation_degrees"], json!(0));
        assert_eq!(outcome.metrics["audio.count"], json!(1));
        assert_eq!(outcome.metrics["audio.0.codec"], json!("aac"));
        assert_eq!(outcome.metrics["audio.0.channels"], json!(1));
        assert_eq!(outcome.metrics["audio.0.sample_rate"], json!(44_100));
        assert!(outcome.findings.is_empty());
        assert!(outcome.metrics["container.format_name"]
            .as_str()
            .expect("format name")
            .contains("mp4"));
    }

    #[test]
    fn rotation_becomes_an_info_finding() {
        let json = r#"{
            "streams": [{
                "index": 0,
                "codec_type": "video",
                "codec_name": "h264",
                "width": 1920,
                "height": 1080,
                "side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}]
            }],
            "format": {"duration": "10.0"}
        }"#;
        let outcome = outcome_from_probe(&MediaProbe::parse(json).expect("parse"));
        assert_eq!(outcome.metrics["video.0.rotation_degrees"], json!(90));
        let finding = outcome
            .findings
            .iter()
            .find(|finding| finding.code == "video_rotation")
            .expect("rotation finding");
        assert_eq!(finding.severity, Severity::Info);
        assert!(finding.message.contains("90 degrees"));
    }

    #[test]
    fn missing_streams_is_a_warning() {
        let outcome = outcome_from_probe(&MediaProbe::parse(r#"{"format": {}}"#).expect("parse"));
        assert_eq!(outcome.summary, "no media streams found");
        assert_eq!(outcome.findings.len(), 1);
        assert_eq!(outcome.findings[0].code, "no_streams");
        assert_eq!(outcome.findings[0].severity, Severity::Warning);
    }

    #[test]
    fn missing_ffprobe_reports_an_actionable_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input_path = dir.path().join("clip.mp4");
        std::fs::write(&input_path, b"not really a video").expect("write");
        let input = AnalyzerInput::from_file(&input_path).expect("input");
        let analyzer = StreamInfo::with_ffprobe(dir.path().join("no-such-ffprobe"));
        let error = analyzer
            .run(
                &input,
                &analyzer.default_params(),
                &RunContext::detached("r1", dir.path().join("evidence")),
            )
            .expect_err("must fail");
        assert!(error.to_string().contains("cannot run ffprobe"));
    }
}
