# Analysis

> Status: framework implemented (M7-T01) and media probe implemented (M7-T03).
> Remaining media analyzers land through M7-T04..T14 with their own parameter
> documentation and golden-file tests. This page defines the framework contracts
> and the OTT rollup model; parameters are filled in as analyzers ship.

## Framework contract

```rust
pub trait Analyzer: Send + Sync {
    fn id(&self) -> &'static str;                  // stable id
    fn description(&self) -> &'static str;         // human + LLM-consumable
    fn inputs(&self) -> &'static [InputKind];      // image | video | audio | sequence | any
    fn params_schema(&self) -> serde_json::Value;  // JSON Schema, validated before run
    fn default_params(&self) -> serde_json::Value;
    fn run(&self, input: &AnalyzerInput, params: &Value, ctx: &RunContext) -> Result<AnalyzerOutcome>;
}
```

- `watchdog-analyzers` owns the registry, runner, report model, file store and HTML renderer.
- Reports are **versioned JSON** (`"schema": "watchdog.report.v1"`, `"version": 1`) and must
  validate against [report-schema.json](report-schema.json).
- Findings carry `start_ms`/`end_ms` or `frame_index`, `severity`
  (`info|warning|critical`), a stable `code`, `message` and an optional `evidence` path.
- Cancellation is cooperative (`RunContext::is_cancelled`); analyzers stop between work units
  and return `AnalyzerError::Cancelled`. Progress events carry analyzer, stage, current and
  total units.
- Evidence files live under `<data_dir>/reports/<report-id>/evidence/`.

## Running an analysis

```bash
# Byte-oriented framework smoke test; works with no ffmpeg installed.
watchdog analyze run --file ./capture.mp4

# Pick analyzers and override parameters (JSON keyed by analyzer id).
watchdog analyze run --file ./capture.mp4 --analyzers file_checksum \
  --params '{"file_checksum":{"chunk_size":65536}}' --json

watchdog analyze list-analyzers --json
watchdog analyze report <report-id> --format html --output report.html

# Container and stream metadata with the bundled ffprobe (M7-T03).
watchdog analyze probe --file ./capture.mp4
watchdog analyze probe --file ./capture.mp4 --json
```

`--media-id` is reserved for the M5 media store; until then input comes from `--file`.
Analyzer parameter objects are validated against each analyzer's JSON Schema before the run;
invalid parameters fail only that analyzer and appear in the report (`status: "failed"`).
Ctrl+C cancels cooperatively and still stores a `cancelled` report with partial results.

### Report storage

```text
<data_dir>/reports/<id>.json       canonical report
<data_dir>/reports/<id>.html       standalone HTML rendering
<data_dir>/reports/<id>/evidence/  thumbnails and heatmaps
```

Report ids embed the UTC creation second, the process id and a sequence number; the store
rejects ids with path separators or other unsafe characters.

### Built-in framework analyzer

| Analyzer id | Inputs | Metrics | Purpose |
|---|---|---|---|
| `file_checksum` | any | `size_bytes`, `sha256`, `chunk_size` | reference analyzer: streaming progress, cancellation, deterministic digest |
| `stream_info` | video, audio | `container.*`, `video.<n>.*`, `audio.<n>.*` | ffprobe metadata: codec, resolution, fps, duration, bitrate, audio streams, rotation (M7-T03) |

### Media probe (M7-T03)

`watchdog-media` wraps the bundled ffprobe with
`ffprobe -v error -print_format json -show_format -show_streams` and normalizes the
output into `watchdog_media::probe::MediaProbe`:

- `format`: container names, duration in milliseconds, byte size and overall bitrate.
- `video_streams`: codec/profile, width/height, pixel format, nominal and average frame
  rate, duration, bitrate, frame count, language and **clockwise display rotation**.
  ffprobe reports the display-matrix angle counter-clockwise, so `-90` becomes `90`;
  the legacy `rotate` tag is the fallback.
- `audio_streams`: codec/profile, channels, channel layout, sample rate, bitrate,
  duration and language.

`watchdog analyze probe --file PATH` prints this directly (`--json` emits the
normalized structure). The `stream_info` analyzer runs the same probe inside a report:
the summary is a one-line description, metrics are flattened as `container.format_name`,
`container.duration_ms`, `video.0.codec`, `video.0.frame_rate`,
`video.0.rotation_degrees`, `audio.0.sample_rate`, and so on (one `video.<n>`/`audio.<n>`
group per stream). It emits an info finding for non-zero rotation and for multiple audio
streams, and a warning when the container has no audio or video stream. It takes no
parameters.

Unit tests parse a committed real ffprobe 8.1.4 snapshot
(`tests/fixtures/probe/clean-4s.json`) and also cover side-data rotation, the legacy
rotation tag, `0/0` frame rates and missing-binary errors, so `cargo test` needs no
ffprobe installed.

## Bundled ffmpeg analyzers (M7)

| Analyzer id | ffmpeg basis | Parameters (planned) |
|---|---|---|
| `blackdetect` | `blackdetect` + all-one-colour (luma histogram) | `pix_th`, `pic_th`, `min_duration_ms`, `all_colors` (black/white/green/blue) |
| `freezedetect` | `freezedetect` + native frame-hash cross-check | `noise_tolerance_db`, `min_duration_ms`, `region_mask` |
| `audio_silence` | `silencedetect` | `noise_db`, `min_duration_ms` |
| `loudness` | `ebur128` | `target_lufs`, `true_peak_dbtp` |
| `scene_changes` | `scdet` / `select=gt(scene,…)` | `threshold` |
| `signalstats` | `signalstats` | region, per-channel luma/chroma/sat min/max/avg |
| `duplicate_frames` | `scdet`/`select` scene scores + native frame hashing (`mpdecimate` is GPL-only and not bundled) | `dup_threshold` |
| `effective_fps` | pts deltas + variance | — |
| `psnr` / `ssim` / `vmaf` | `psnr`, `ssim`, `vmaf` (only if the bundled build supports it) | reference path, alignment |

## Native image analyzers (Rust, no ffmpeg)

`image_diff` (pixel + SSIM, region masks, tolerance), `black_white_solid` frame detection,
`stuck_sequence` detection across a burst, `roi_compare`, `template_match` (spinner/logo/
error screens, multi-scale, confidence), `sharpness` (variance of Laplacian),
`brightness_histogram` (clipping %, exposure).

## OTT rollup report

One synthesized verdict from the analyzers above, with user-defined rules:

| Rule (example) | Default | Meaning |
|---|---|---|
| `max_buffering_events` | `0` | spinner-correlated freeze+audio-gap count |
| `max_buffering_total_ms` | `0` | summed buffering duration |
| `max_black_ms` | `500` | longest black screen tolerated |
| `max_black_count` | `0` | number of black screens tolerated |
| `max_freeze_ms` | `200` | longest stuck frame tolerated |
| `max_startup_ms` | `5000` | trigger → first stable non-black frame (needs trigger ts) |
| `min_effective_fps` | `23.0` | effective fps must stay above |
| `max_dropped_frame_pct` | `1.0` | duplicate/dropped ratio |

Report includes: per-rule pass/fail, overall `verdict: pass|fail`, plain-language summary,
timeline of events, thumbnails of offending frames. Sample JSON and HTML renderings land in
this file during M7.

### How buffering is derived

A **buffering event** = spinner template match ∪ (freeze period overlapping audio gap /
loudness dip) correlated within a sliding window; events are merged with gap ≤ 1 s. Count,
total duration, longest duration, and first start are reported. False positives (spinner on
static menus) are mitigated by requiring motion entropy drop or audio/silence correlation;
tunable via `buffering.min_confidence` and documented when tuning matters.

### Start-up time

From a caller-supplied trigger timestamp (impresario passes it in `POST /analyses` as
`trigger_ms`) to the first frame that is (a) not near-black, (b) no active spinner match,
(c) stable for `startup.stable_frames` consecutive frames. The report measures and
propagates this even if the operator didn't mean it as a "startup" test.

## Fixture reference

See [../tests/fixtures/README.md](../tests/fixtures/README.md) for the committed media
used by these analyzers.
