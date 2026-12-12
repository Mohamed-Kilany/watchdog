//! `watchdog analyze` — run analyzers and read reports.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use clap::Subcommand;
use serde_json::Value;

use watchdog_analyzers::builtin::StreamInfo;
use watchdog_analyzers::{
    AnalyzerError, AnalyzerInput, CancellationToken, FileReportStore, ProgressEvent, ProgressSink,
    Registry, Report, RunOptions, RunStatus,
};
use watchdog_core::config::Config;
use watchdog_core::error::{ErrorCode, WatchdogError};
use watchdog_core::paths;
use watchdog_media::probe::MediaProbe;

use super::not_implemented;

/// Analysis subcommands.
#[derive(Debug, Subcommand)]
pub enum AnalyzeCommand {
    /// Run analyzers against a file (library media ids arrive with M5).
    Run {
        /// File to analyze.
        #[arg(long, value_name = "PATH")]
        file: Option<PathBuf>,
        /// Media id from the library (not available until M5).
        #[arg(long, value_name = "ID", conflicts_with = "file")]
        media_id: Option<String>,
        /// Comma-separated analyzer ids (default: every analyzer accepting the input).
        #[arg(long, value_name = "IDS")]
        analyzers: Option<String>,
        /// JSON object of per-analyzer parameters, keyed by analyzer id.
        #[arg(long, value_name = "JSON", default_value = "{}")]
        params: String,
        /// Print the full JSON report to stdout.
        #[arg(long)]
        json: bool,
    },
    /// Print container and stream metadata with the bundled ffprobe.
    Probe {
        /// File to probe.
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
        /// Emit the normalized probe as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print a stored report.
    Report {
        /// Report id (also the JSON/HTML file stem).
        report_id: String,
        /// Output format: json or html.
        #[arg(long, default_value = "json")]
        format: String,
        /// Write to a file instead of stdout.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
    /// List available analyzers and their parameter schemas.
    ListAnalyzers {
        /// Emit raw JSON.
        #[arg(long)]
        json: bool,
    },
}

/// Entry point.
pub fn run(cmd: &AnalyzeCommand, cfg: &Config) -> watchdog_core::Result<()> {
    let store = FileReportStore::new(paths::DataPaths::resolve(&cfg.data_dir).reports);
    match cmd {
        AnalyzeCommand::Run {
            file,
            media_id,
            analyzers,
            params,
            json,
        } => run_analysis(
            cfg,
            &store,
            file.as_deref(),
            media_id.as_deref(),
            analyzers.as_deref(),
            params,
            *json,
        ),
        AnalyzeCommand::Probe { file, json } => probe_file(cfg, file, *json),
        AnalyzeCommand::Report {
            report_id,
            format,
            output,
        } => show_report(&store, report_id, format, output.as_deref()),
        AnalyzeCommand::ListAnalyzers { json } => list_analyzers(*json),
    }
}

fn run_analysis(
    cfg: &Config,
    store: &FileReportStore,
    file: Option<&Path>,
    media_id: Option<&str>,
    analyzers: Option<&str>,
    params: &str,
    json: bool,
) -> watchdog_core::Result<()> {
    if media_id.is_some() {
        return Err(not_implemented(
            "analysis of library media ids",
            "M5 / M7-T15 (docs/PROGRESS.md); pass --file <PATH> for now",
        ));
    }
    let Some(file) = file else {
        return Err(invalid(
            "pass --file <PATH> (or --media-id once the media store lands)",
        ));
    };

    let input = AnalyzerInput::from_file(file).map_err(map_analyzer)?;
    let analyzer_ids = parse_ids(analyzers);
    let params = parse_params(params)?;
    let registry = registry_for(cfg);

    let cancel = CancellationToken::new();
    let handler_cancel = cancel.clone();
    if let Err(error) = ctrlc::set_handler(move || handler_cancel.cancel()) {
        tracing::warn!(%error, "could not install Ctrl+C handler; cancellation unavailable");
    }

    let options = RunOptions {
        analyzer_ids,
        params,
        cancel,
        progress: progress_sink(),
    };
    let report =
        watchdog_analyzers::run(&registry, &input, options, store).map_err(map_analyzer)?;

    if json {
        let text = serde_json::to_string_pretty(&report).map_err(|error| {
            WatchdogError::new(
                ErrorCode::Internal,
                format!("cannot serialize report: {error}"),
            )
            .with_source(error)
        })?;
        println!("{text}");
    } else {
        print_summary(&report, store);
    }

    if report.status == RunStatus::Cancelled {
        return Err(WatchdogError::new(
            ErrorCode::AnalysisFailed,
            format!("analysis {} was cancelled", report.id),
        )
        .with_hint(format!(
            "the partial report is stored at {}",
            store.json_path(&report.id).display()
        )));
    }
    Ok(())
}

/// Registry with the host's resolved ffprobe wired into `stream_info`.
///
/// A missing toolchain is not fatal here: `file_checksum` and the report
/// pipeline still work, and `stream_info` reports the actionable ffprobe error.
fn registry_for(cfg: &Config) -> Registry {
    let mut registry = Registry::with_builtins();
    match watchdog_media::tools::resolve(&cfg.data_dir, cfg.ffmpeg_path.as_deref()) {
        Ok(tools) => registry.register(StreamInfo::with_ffprobe(tools.ffprobe)),
        Err(error) => tracing::warn!(
            %error,
            "ffprobe could not be resolved; stream_info will look for ffprobe on PATH"
        ),
    }
    registry
}

fn probe_file(cfg: &Config, file: &Path, json: bool) -> watchdog_core::Result<()> {
    let tools = watchdog_media::tools::resolve(&cfg.data_dir, cfg.ffmpeg_path.as_deref())?;
    let probe = watchdog_media::probe::probe(&tools.ffprobe, file)?;
    if json {
        let text = serde_json::to_string_pretty(&probe).map_err(|error| {
            WatchdogError::new(
                ErrorCode::Internal,
                format!("cannot serialize probe: {error}"),
            )
            .with_source(error)
        })?;
        println!("{text}");
        return Ok(());
    }
    print_probe(file, &probe);
    Ok(())
}

fn print_probe(file: &Path, probe: &MediaProbe) {
    println!("file      {}", file.display());
    println!(
        "format    {}",
        probe.format.format_name.as_deref().unwrap_or("unknown")
    );
    if let Some(duration_ms) = probe.format.duration_ms {
        println!("duration  {:.2} s", duration_ms as f64 / 1000.0);
    }
    if let Some(size_bytes) = probe.format.size_bytes {
        println!("size      {size_bytes} bytes");
    }
    if let Some(bit_rate) = probe.format.bit_rate {
        println!("bitrate   {bit_rate} bit/s");
    }
    for (position, video) in probe.video_streams.iter().enumerate() {
        let mut facts = vec![format!(
            "{} {}x{}",
            video.codec.as_deref().unwrap_or("video"),
            video.width.unwrap_or(0),
            video.height.unwrap_or(0)
        )];
        if let Some(frame_rate) = video.frame_rate {
            facts.push(format!("{frame_rate:.2} fps"));
        }
        if let Some(pixel_format) = &video.pixel_format {
            facts.push(pixel_format.clone());
        }
        if let Some(profile) = &video.profile {
            facts.push(profile.clone());
        }
        if video.rotation_degrees % 360 != 0 {
            facts.push(format!("rotation {} deg", video.rotation_degrees));
        }
        println!("video {position}  {}", facts.join(", "));
    }
    for (position, audio) in probe.audio_streams.iter().enumerate() {
        let mut facts = vec![audio.codec.as_deref().unwrap_or("audio").to_string()];
        if let Some(channels) = audio.channels {
            facts.push(format!("{channels} ch"));
        }
        if let Some(channel_layout) = &audio.channel_layout {
            facts.push(channel_layout.clone());
        }
        if let Some(sample_rate) = audio.sample_rate {
            facts.push(format!("{sample_rate} Hz"));
        }
        println!("audio {position}  {}", facts.join(", "));
    }
}

fn show_report(
    store: &FileReportStore,
    report_id: &str,
    format: &str,
    output: Option<&Path>,
) -> watchdog_core::Result<()> {
    let report = store.load(report_id).map_err(map_analyzer)?;
    let text = match format {
        "json" => serde_json::to_string_pretty(&report).map_err(|error| {
            WatchdogError::new(
                ErrorCode::Internal,
                format!("cannot serialize report: {error}"),
            )
            .with_source(error)
        })?,
        "html" => watchdog_analyzers::html::render(&report),
        other => {
            return Err(invalid(format!(
                "unknown report format '{other}'; use json or html"
            )))
        }
    };
    write_or_print(&text, output)
}

fn list_analyzers(json: bool) -> watchdog_core::Result<()> {
    let registry = Registry::with_builtins();
    let analyzers = registry.list();
    if json {
        let text = serde_json::to_string_pretty(&analyzers).map_err(|error| {
            WatchdogError::new(
                ErrorCode::Internal,
                format!("cannot serialize analyzers: {error}"),
            )
            .with_source(error)
        })?;
        println!("{text}");
        return Ok(());
    }

    let id_width = analyzers
        .iter()
        .map(|analyzer| analyzer.id.len())
        .max()
        .unwrap_or(2)
        .max(2);
    println!("{:<id_width$}  {:<18}  DESCRIPTION", "ID", "INPUTS");
    for analyzer in &analyzers {
        let inputs = analyzer
            .inputs
            .iter()
            .map(|kind| kind.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        println!(
            "{:<id_width$}  {:<18}  {}",
            analyzer.id, inputs, analyzer.description
        );
    }
    Ok(())
}

fn print_summary(report: &Report, store: &FileReportStore) {
    println!("report    {} ({})", report.id, report.status.as_str());
    println!(
        "input     {} ({} bytes, {})",
        report.input.path, report.input.size_bytes, report.input.kind
    );
    println!(
        "analyzers {} completed, {} failed, {} cancelled, {} skipped",
        report.summary.analyzers_completed,
        report.summary.analyzers_failed,
        report.summary.analyzers_cancelled,
        report.summary.analyzers_skipped
    );
    println!(
        "findings  {} critical, {} warning, {} info",
        report.summary.findings.critical,
        report.summary.findings.warning,
        report.summary.findings.info
    );
    println!("json      {}", store.json_path(&report.id).display());
    println!("html      {}", store.html_path(&report.id).display());
}

fn parse_ids(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_params(raw: &str) -> watchdog_core::Result<BTreeMap<String, Value>> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|error| invalid(format!("--params is not valid JSON: {error}")))?;
    match value {
        Value::Object(map) => Ok(map.into_iter().collect()),
        _ => Err(invalid(
            "--params must be a JSON object keyed by analyzer id",
        )),
    }
}

fn progress_sink() -> ProgressSink {
    let last = Arc::new(Mutex::new((String::new(), u64::MAX)));
    Arc::new(move |event: &ProgressEvent| {
        let bucket = event.percent().unwrap_or(u64::MAX);
        let stage = format!("{}:{}", event.analyzer, event.stage);
        let Ok(mut state) = last.lock() else {
            return;
        };
        if state.0 == stage && state.1 == bucket {
            return;
        }
        *state = (stage, bucket);
        match event.percent() {
            Some(percent) => eprintln!(
                "[{}] {} {percent}% ({}/{})",
                event.analyzer, event.stage, event.current, event.total
            ),
            None => eprintln!(
                "[{}] {} {}{}",
                event.analyzer,
                event.stage,
                event.current,
                event
                    .message
                    .as_deref()
                    .map(|message| format!(" {message}"))
                    .unwrap_or_default()
            ),
        }
    })
}

fn write_or_print(text: &str, output: Option<&Path>) -> watchdog_core::Result<()> {
    match output {
        Some(path) => std::fs::write(path, text).map_err(|error| {
            WatchdogError::new(
                ErrorCode::IoError,
                format!("cannot write {}: {error}", path.display()),
            )
            .with_source(error)
        }),
        None => {
            print!("{text}");
            if !text.ends_with('\n') {
                println!();
            }
            Ok(())
        }
    }
}

fn map_analyzer(error: AnalyzerError) -> WatchdogError {
    let code = match &error {
        AnalyzerError::UnknownAnalyzer(_)
        | AnalyzerError::InvalidParams { .. }
        | AnalyzerError::InvalidSchema { .. }
        | AnalyzerError::UnsupportedInput { .. }
        | AnalyzerError::UnsupportedInputKind(_) => ErrorCode::AnalyzerError,
        AnalyzerError::ReportNotFound(_)
        | AnalyzerError::InvalidReportId(_)
        | AnalyzerError::InputNotFound(_) => ErrorCode::NotFound,
        AnalyzerError::Cancelled
        | AnalyzerError::Message(_)
        | AnalyzerError::Io(_)
        | AnalyzerError::Json(_) => ErrorCode::AnalysisFailed,
    };
    let message = error.to_string();
    WatchdogError::new(code, message).with_source(error)
}

fn invalid(message: impl Into<String>) -> WatchdogError {
    WatchdogError::new(ErrorCode::InvalidRequest, message)
}
