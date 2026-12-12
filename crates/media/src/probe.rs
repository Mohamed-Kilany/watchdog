//! ffprobe wrapper: container and stream metadata for the analyzers and the CLI.
//!
//! The host resolves the bundled `ffprobe` through [`crate::tools`]; this module
//! runs it with `-show_format -show_streams` and normalizes the JSON into stable
//! Rust types. `watchdog analyze probe` prints them directly and the
//! `stream_info` analyzer stores them as report metrics.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use watchdog_core::error::{ErrorCode, Result, WatchdogError};

/// ffprobe invocation shared by the CLI and the analyzers.
const PROBE_ARGS: [&str; 6] = [
    "-v",
    "error",
    "-print_format",
    "json",
    "-show_format",
    "-show_streams",
];

/// Container-level metadata.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatInfo {
    /// Comma-separated container names reported by ffprobe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format_name: Option<String>,
    /// Human-readable container name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format_long_name: Option<String>,
    /// Container duration in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// File size in bytes as recorded in the container.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// Overall bit rate in bits per second.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<u64>,
}

/// One video stream.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoStream {
    /// Stream index inside the container.
    pub index: u32,
    /// Codec name (`h264`, `hevc`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// Codec profile (`High`, `Main`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Coded width in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Coded height in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Pixel format (`yuv420p`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixel_format: Option<String>,
    /// Nominal frame rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_rate: Option<f64>,
    /// Average frame rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub average_frame_rate: Option<f64>,
    /// Stream duration in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Stream bit rate in bits per second.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<u64>,
    /// Number of frames when the container reports it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_count: Option<u64>,
    /// Clockwise rotation needed for display (`0`, `90`, `180`, `270`).
    pub rotation_degrees: u16,
    /// Stream language tag when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// One audio stream.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioStream {
    /// Stream index inside the container.
    pub index: u32,
    /// Codec name (`aac`, `opus`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    /// Codec profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Channel count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    /// Channel layout (`mono`, `stereo`, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_layout: Option<String>,
    /// Sample rate in Hz.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u64>,
    /// Stream bit rate in bits per second.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit_rate: Option<u64>,
    /// Stream duration in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Stream language tag when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Normalized ffprobe result: container plus every audio/video stream.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaProbe {
    /// Container metadata.
    pub format: FormatInfo,
    /// Video streams in container order.
    pub video_streams: Vec<VideoStream>,
    /// Audio streams in container order.
    pub audio_streams: Vec<AudioStream>,
}

impl MediaProbe {
    /// Parse ffprobe JSON (the output of [`PROBE_ARGS`]).
    pub fn parse(json: &str) -> Result<Self> {
        let raw: RawProbe = serde_json::from_str(json).map_err(|error| {
            WatchdogError::new(
                ErrorCode::AnalysisFailed,
                format!("cannot parse ffprobe JSON: {error}"),
            )
            .with_source(error)
        })?;

        let format = raw.format.map(FormatInfo::from_raw).unwrap_or_default();
        let mut video_streams = Vec::new();
        let mut audio_streams = Vec::new();
        for stream in raw.streams {
            match stream.codec_type.as_deref() {
                Some("video") => video_streams.push(VideoStream::from_raw(stream)),
                Some("audio") => audio_streams.push(AudioStream::from_raw(stream)),
                _ => {}
            }
        }
        Ok(Self {
            format,
            video_streams,
            audio_streams,
        })
    }

    /// One-line description used by the analyzer summary and the CLI.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(video) = self.video_streams.first() {
            let codec = video.codec.as_deref().unwrap_or("video");
            let size = match (video.width, video.height) {
                (Some(width), Some(height)) => format!(" {width}x{height}"),
                _ => String::new(),
            };
            let fps = video
                .frame_rate
                .map(|fps| format!(" @ {fps:.2} fps"))
                .unwrap_or_default();
            let rotation = if video.rotation_degrees % 360 != 0 {
                format!(" (rotation {} deg)", video.rotation_degrees)
            } else {
                String::new()
            };
            parts.push(format!("{codec}{size}{fps}{rotation}"));
        }
        if let Some(audio) = self.audio_streams.first() {
            let codec = audio.codec.as_deref().unwrap_or("audio");
            let channels = audio
                .channels
                .map(|channels| format!(" {channels} ch"))
                .unwrap_or_default();
            let rate = audio
                .sample_rate
                .map(|rate| format!(" {rate} Hz"))
                .unwrap_or_default();
            let extra = if self.audio_streams.len() > 1 {
                format!(", {} audio streams", self.audio_streams.len())
            } else {
                String::new()
            };
            parts.push(format!("{codec}{channels}{rate}{extra}"));
        }
        let duration = self
            .format
            .duration_ms
            .map(|ms| format!("{:.2} s", ms as f64 / 1000.0));
        match (parts.is_empty(), duration) {
            (true, Some(duration)) => duration,
            (true, None) => "no media streams found".to_string(),
            (false, Some(duration)) => format!("{}; {duration}", parts.join("; ")),
            (false, None) => parts.join("; "),
        }
    }
}

impl FormatInfo {
    fn from_raw(raw: RawFormat) -> Self {
        Self {
            format_name: raw.format_name,
            format_long_name: raw.format_long_name,
            duration_ms: seconds_to_ms(raw.duration.as_ref()),
            size_bytes: unsigned(raw.size.as_ref()),
            bit_rate: unsigned(raw.bit_rate.as_ref()),
        }
    }
}

impl VideoStream {
    fn from_raw(raw: RawStream) -> Self {
        let rotation_degrees = rotation_degrees(&raw);
        Self {
            index: raw.index.unwrap_or(0),
            codec: raw.codec_name,
            profile: raw.profile,
            width: raw.width,
            height: raw.height,
            pixel_format: raw.pix_fmt,
            frame_rate: raw.r_frame_rate.as_deref().and_then(parse_rational),
            average_frame_rate: raw.avg_frame_rate.as_deref().and_then(parse_rational),
            duration_ms: seconds_to_ms(raw.duration.as_ref()),
            bit_rate: unsigned(raw.bit_rate.as_ref()),
            frame_count: unsigned(raw.nb_frames.as_ref()),
            rotation_degrees,
            language: raw.tags.and_then(|tags| tags.language),
        }
    }
}

impl AudioStream {
    fn from_raw(raw: RawStream) -> Self {
        Self {
            index: raw.index.unwrap_or(0),
            codec: raw.codec_name,
            profile: raw.profile,
            channels: raw.channels,
            channel_layout: raw.channel_layout,
            sample_rate: unsigned(raw.sample_rate.as_ref()),
            bit_rate: unsigned(raw.bit_rate.as_ref()),
            duration_ms: seconds_to_ms(raw.duration.as_ref()),
            language: raw.tags.and_then(|tags| tags.language),
        }
    }
}

/// Run `ffprobe` against a local file and normalize the metadata.
pub fn probe(ffprobe: &Path, input: &Path) -> Result<MediaProbe> {
    if !input.is_file() {
        return Err(WatchdogError::new(
            ErrorCode::NotFound,
            format!("media file not found: {}", input.display()),
        ));
    }

    let output = Command::new(ffprobe)
        .args(PROBE_ARGS)
        .arg(input)
        .output()
        .map_err(|error| {
            WatchdogError::new(
                ErrorCode::NotFound,
                format!("cannot run ffprobe at {}: {error}", ffprobe.display()),
            )
            .with_source(error)
            .with_hint("run `watchdog doctor` to verify the bundled ffmpeg/ffprobe tools")
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        let message = if detail.is_empty() {
            format!(
                "ffprobe failed for {} (exit status {})",
                input.display(),
                output.status
            )
        } else {
            format!(
                "ffprobe failed for {}: {}",
                input.display(),
                truncate(detail, 2000)
            )
        };
        return Err(WatchdogError::new(ErrorCode::AnalysisFailed, message));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    MediaProbe::parse(&text)
}

/// Clockwise display rotation. ffprobe reports the display-matrix angle
/// counter-clockwise, while players and operators talk about the clockwise
/// rotation applied for display, so a `-90` matrix becomes `90`.
fn rotation_degrees(stream: &RawStream) -> u16 {
    let side_data = stream
        .side_data_list
        .iter()
        .find_map(|data| number(data.rotation.as_ref()));
    let clockwise = match side_data {
        Some(value) => -value,
        None => number(stream.tags.as_ref().and_then(|tags| tags.rotate.as_ref())).unwrap_or(0.0),
    };
    if !clockwise.is_finite() {
        return 0;
    }
    // `rem_euclid` yields [0, 360); the `as` cast saturates and cannot wrap.
    clockwise.round().rem_euclid(360.0) as u16
}

fn parse_rational(text: &str) -> Option<f64> {
    let (numerator, denominator) = text.split_once('/')?;
    let numerator: f64 = numerator.trim().parse().ok()?;
    let denominator: f64 = denominator.trim().parse().ok()?;
    if numerator > 0.0 && denominator > 0.0 {
        Some(numerator / denominator)
    } else {
        None
    }
}

fn seconds_to_ms(value: Option<&Value>) -> Option<u64> {
    let seconds = number(value)?;
    if seconds.is_finite() && seconds >= 0.0 {
        Some((seconds * 1000.0).round() as u64)
    } else {
        None
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn unsigned(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(number) => number.as_u64().or_else(|| {
            let float = number.as_f64()?;
            if float.is_finite() && float >= 0.0 {
                Some(float.round() as u64)
            } else {
                None
            }
        }),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push_str("...");
        out
    }
}

#[derive(Debug, Deserialize)]
struct RawProbe {
    #[serde(default)]
    streams: Vec<RawStream>,
    #[serde(default)]
    format: Option<RawFormat>,
}

#[derive(Debug, Deserialize)]
struct RawFormat {
    #[serde(default)]
    format_name: Option<String>,
    #[serde(default)]
    format_long_name: Option<String>,
    #[serde(default)]
    duration: Option<Value>,
    #[serde(default)]
    size: Option<Value>,
    #[serde(default)]
    bit_rate: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawStream {
    #[serde(default)]
    index: Option<u32>,
    #[serde(default)]
    codec_type: Option<String>,
    #[serde(default)]
    codec_name: Option<String>,
    #[serde(default)]
    profile: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    pix_fmt: Option<String>,
    #[serde(default)]
    r_frame_rate: Option<String>,
    #[serde(default)]
    avg_frame_rate: Option<String>,
    #[serde(default)]
    duration: Option<Value>,
    #[serde(default)]
    bit_rate: Option<Value>,
    #[serde(default)]
    nb_frames: Option<Value>,
    #[serde(default)]
    channels: Option<u32>,
    #[serde(default)]
    channel_layout: Option<String>,
    #[serde(default)]
    sample_rate: Option<Value>,
    #[serde(default)]
    tags: Option<RawTags>,
    #[serde(default)]
    side_data_list: Vec<RawSideData>,
}

#[derive(Debug, Deserialize)]
struct RawTags {
    #[serde(default)]
    rotate: Option<Value>,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawSideData {
    #[serde(default)]
    rotation: Option<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real ffprobe 8.1.4 output for `tests/fixtures/video/clean-4s.mp4`
    /// (testsrc2 320x240 @ 12 fps + a 440 Hz mono AAC tone).
    const CLEAN_FIXTURE: &str = include_str!("../../../tests/fixtures/probe/clean-4s.json");

    #[test]
    fn parses_the_clean_fixture() {
        let probe = MediaProbe::parse(CLEAN_FIXTURE).expect("parse fixture");
        assert_eq!(
            probe.format.format_name.as_deref(),
            Some("mov,mp4,m4a,3gp,3g2,mj2")
        );
        assert_eq!(probe.format.duration_ms, Some(4000));
        assert_eq!(probe.format.size_bytes, Some(209_568));
        assert_eq!(probe.format.bit_rate, Some(419_136));

        let video = &probe.video_streams[0];
        assert_eq!(probe.video_streams.len(), 1);
        assert_eq!(video.codec.as_deref(), Some("h264"));
        assert_eq!((video.width, video.height), (Some(320), Some(240)));
        assert_eq!(video.frame_rate, Some(12.0));
        assert_eq!(video.average_frame_rate, Some(12.0));
        assert_eq!(video.pixel_format.as_deref(), Some("yuv420p"));
        assert_eq!(video.rotation_degrees, 0);

        let audio = &probe.audio_streams[0];
        assert_eq!(probe.audio_streams.len(), 1);
        assert_eq!(audio.codec.as_deref(), Some("aac"));
        assert_eq!(audio.channels, Some(1));
        assert_eq!(audio.sample_rate, Some(44_100));

        let summary = probe.summary();
        assert!(summary.contains("h264 320x240 @ 12.00 fps"), "{summary}");
        assert!(summary.contains("aac 1 ch 44100 Hz"), "{summary}");
        assert!(summary.ends_with("4.00 s"), "{summary}");
    }

    #[test]
    fn side_data_rotation_is_normalized_to_clockwise_degrees() {
        let json = r#"{
            "streams": [{
                "index": 0,
                "codec_type": "video",
                "side_data_list": [{"side_data_type": "Display Matrix", "rotation": -90}]
            }]
        }"#;
        let probe = MediaProbe::parse(json).expect("parse");
        assert_eq!(probe.video_streams[0].rotation_degrees, 90);
        assert!(probe.summary().contains("rotation 90 deg"));
    }

    #[test]
    fn rotation_tag_is_the_fallback() {
        let json = r#"{
            "streams": [{"codec_type": "video", "tags": {"rotate": "270"}}]
        }"#;
        let probe = MediaProbe::parse(json).expect("parse");
        assert_eq!(probe.video_streams[0].rotation_degrees, 270);
    }

    #[test]
    fn zero_denominator_frame_rate_is_ignored() {
        let json = r#"{
            "streams": [{
                "codec_type": "audio",
                "r_frame_rate": "0/0",
                "avg_frame_rate": "0/0",
                "sample_rate": "48000"
            }]
        }"#;
        let probe = MediaProbe::parse(json).expect("parse");
        assert!(probe.audio_streams[0].duration_ms.is_none());
        assert_eq!(probe.audio_streams[0].sample_rate, Some(48_000));
        assert_eq!(probe.audio_streams[0].codec, None);
    }

    #[test]
    fn missing_binary_is_a_clear_not_found_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("sample.mp4");
        std::fs::write(&input, b"not really a video").expect("write");
        let missing = dir.path().join("no-such-ffprobe");
        let error = probe(&missing, &input).expect_err("must fail");
        assert_eq!(error.code, ErrorCode::NotFound);
        assert!(error.to_string().contains("cannot run ffprobe"));
    }

    #[test]
    fn missing_input_is_rejected_before_running_ffprobe() {
        let error = probe(Path::new("ffprobe"), Path::new("definitely-missing.mp4"))
            .expect_err("must fail");
        assert_eq!(error.code, ErrorCode::NotFound);
        assert!(error.to_string().contains("media file not found"));
    }
}
