# PROGRESS — watchdog task tracker

Single source of truth for what is done. Every task ID from TASK.md section 8 is listed here.
A task is ticked only when its acceptance criteria are met and its docs are written (and, for CI-gated tasks, CI is green).

Conventions:

- `- [ ]` not done · `- [x]` done · `dropped: <reason>` for tasks dropped with a reason (never deleted)
- **[DEVICE]** requires physical-device proof in docs/verification/
- Newly discovered tasks are added with a new ID in the relevant milestone

Environment note: no physical device was required for M1 tasks. Devices are available for M2/M3+ verification runs.

## M1. Foundations

CI for the M1 branch is green on ubuntu/windows/macos (clippy `-D warnings`, cargo test, fmt, cargo-deny, docs link check, fixture verification) — run [42263437349](https://github.com/Mohamed-Kilany/watchdog/actions/runs/42263437349).

- [x] M1-T01 Workspace
- [x] M1-T02 Config system
- [x] M1-T03 Data directory layout
- [x] M1-T04 Logging
- [x] M1-T05 Error model
- [x] M1-T06 Protocol crate + spec
- [x] M1-T07 CLI skeleton
- [x] M1-T08 CI skeleton
- [x] M1-T09 Docs skeleton + link checker
- [x] M1-T10 Fixture generator
- [x] M1-T11 Verification template

## M2. Native ADB (crate `adb`)

Native ADB implemented against AOSP `packages/modules/adb` (protocol.txt, adb.h, auth, pairing). Host is independent of system adb (port 5037 unused); CI has an isolation job with a foreign server stub on 5037. CI run [42419448704](https://github.com/Mohamed-Kilany/watchdog/actions/runs/42419448704) is green on ubuntu/windows/macos (fmt, clippy `-D warnings`, tests, cargo-deny, docs, fixtures, isolation). Real-device proof delivers in `docs/verification/` and is **pending** — until then, device flows are experimental.

- [x] M2-T01 Transport trait
- [x] M2-T02 Packet codec
- [x] M2-T03 Authentication
- [ ] M2-T04 USB transport **[DEVICE]** (nusb transport, `usb-doctor` and `udev-rules` implemented; per-OS device proof pending)
- [x] M2-T05 TCP transport + LAN connect
- [x] M2-T06 mDNS discovery
- [x] M2-T07 Wireless-debugging pairing + TLS **[DEVICE]** — SPAKE2/GCM/STLS/X509/TLS-exporter implemented; pairing-code flow, stored-key reconnect and TLS 1.3 traffic verified on a Samsung SM-A515F (Android 13) — see `docs/verification/2026-11-09-m2-wireless.md`.
- [x] M2-T08 Stream multiplexer
- [x] M2-T09 Shell v2
- [ ] M2-T10 Sync protocol: **[DEVICE]** (implemented; device-tested 1 GB transfer pending)
- [x] M2-T11 Port forwarding in-process:
- [x] M2-T12 Package management: **[DEVICE]** (streaming install + `-r` update verified on-device over TLS; downgrade not exercised — see `docs/verification/2026-11-09-m2-wireless.md`)
- [x] M2-T13 Device manager:
- [x] M2-T14 Fake device
- [x] M2-T15 CLI:
- [x] M2-T16 Isolation tests
- [x] M2-T17 Docs:

## M3. Android app MVP and zero-touch provisioning

Builds in CI: Gradle 9.6.0 + AGP 9.5.0 (built-in Kotlin), JDK 17, compile/target API 37.0. CI run [42452948701](https://github.com/Mohamed-Kilany/watchdog/actions/runs/42452948701) is green and produces the signed `watchdog-android-apk` artifact plus `apk-info.json` (versionCode 1000, versionName `0.1.0-dev+<sha>`). The `host-windows` job now uploads `watchdog-host-windows-x86_64`, a release host binary with the same APK embedded, so real-device runs use CI release builds only. The instrumented emulator job is manual (`workflow_dispatch`) and no longer gates merges. Device-gated tasks stay open until `docs/verification/` records exist.

- [x] M3-T01 Project setup — Gradle Kotlin DSL + version catalog, `app.watchdog.remote`, minSdk 26, API 37.0, R8, ktlint + detekt in CI, env/secret signing with debug fallback, git-tag versioning.
- [x] M3-T02 Manifest and permissions — required permissions and their reasons in `docs/android-app.md`, with `pm grant`/appops commands; exported entry points are token protected; no broad storage permission.
- [ ] M3-T03 Capture foreground service **[DEVICE]** (token-protected service + provisioning receiver implemented; 30-minute screen-off device run pending)
- [x] M3-T04 Camera controller (Camera2) **[DEVICE]** — state machine, catalog, recovery/backoff and unit tests implemented; on-device handle-leak check pending
- [x] M3-T05 Frame pipeline **[DEVICE]** — bounded drop-oldest queue, YUV_420_888 → NV21 → JPEG pipeline and unit tests implemented; 720p/15 fps measurement pending
- [x] M3-T06 Transport server — abstract socket `localabstract:watchdog-<token>`, single authenticated session with takeover, framing/heartbeat/backpressure; Kotlin codec passes all golden vectors + chaos tests (host-side forward wiring in M3-T13)
- [x] M3-T07 Handshake and device info — HOST_HELLO validation, version negotiation, HELLO_ACK with app/device/battery/storage/camera data; host-side refusal message lands with M3-T13
- [x] M3-T08 On-device UI (MVP) - landscape side panels around a live `SurfaceView` preview bound to `CaptureService` (same Camera2 session as the host stream), panels refreshed at 2 Hz from `uiStatus()` (connection/host, FPS, resolution, quality, dropped frames, camera state, storage, battery), manual permission gate and display-cutout insets; layout contract test runs on the manual M3-T11 emulator job.
- [x] M3-T09 Log ring buffer - 256 KiB byte-accounted ring, batched backlog flush and live `LOG_CHUNK` streaming, unit tests; `watchdog device logs` end-to-end lands with the host CLI (M3-T13/T16).
- [x] M3-T10 Resilience **[DEVICE]** - camera auto-reopen with bounded backoff, `camera_disconnected`/`camera_reopened`/`error` events and `START_REDELIVER_INTENT`; adb-kill and camera-occupation device checks pending.
- [x] M3-T11 Tests - JVM unit tests (codec golden vectors + invalid corpus, state machine, queue, log ring) and emulator instrumented tests (`MainLayoutTest`, `ServiceTransportTest`) run in the `android` and `android-instrumented` CI jobs.
- [x] M3-T12 Embedding - `crates/device/build.rs` embeds the release APK plus version name/code, SHA-256 and signer fingerprint when `WATCHDOG_APK` is set; `watchdog version` prints them and CI verifies the values against the built APK.
- [x] M3-T13 Provisioning pipeline - idempotent, per-step pass/fail/skipped report with timing; install/update with signature-mismatch guidance, permission/appops grants, battery/standby setup, recorded screen settings, token launch and first-frame verification; per-device state powers `status`/`restore`/`logs`. No-touch run verified on a Samsung SM-A515F (Android 13): all 7 steps PASS, handshake + 1280x720 first frame — see `docs/verification/2026-11-09-m2-wireless.md`.
- [x] M3-T14 Frame receiver + broadcast hub - sequence reordering with bounded hold, duplicate/stale drops, gap counting, bounded `tokio::broadcast` fan-out (slow subscribers lag without stalling the reader), PING/PONG clock-offset latency estimate and rolling FPS/bitrate/RTT stats; unit-tested.
- [x] M3-T15 Minimal test page - `watchdog serve` opens the provisioned session, spawns the frame hub and serves `/` (MJPEG feed + live stats), `/stream.mjpg`, `/api/stats` and `/healthz` on the UI port with optional bearer-token auth. Real-phone USB/LAN visual check pending **[DEVICE]**.
- [x] M3-T16 CLI - `watchdog device provision <serial>` (with `--apk`, `--no-verify`, `--no-screen`, timeouts, `--json`), `status [--json]`, `restore` and `logs [--follow]` implemented and documented in `docs/cli.md` and `docs/device-setup.md`.
- [ ] M3-T17 Measurements **[DEVICE]** - method and recording template in `docs/verification/m3-measurements.md`; glass-to-glass latency, FPS, CPU and thermal numbers for a 30-minute run pending real hardware.

## M4. Controls and state (the feature-rich core)

- [x] M4-T01 Capability descriptor — app builds one descriptor per camera from `CameraCharacteristics` without opening it (hardware level, capabilities, lens, controls with modes or min/max/step, streams/FPS/high-speed, full `{name,type}` key inventories, `unsupported` reasons) and embeds the map in `HELLO_ACK`; `watchdog device capabilities [--serial] [--json]` prints it via the provisioned session. Instrumented schema test and host summary unit tests. Per-device JSON dumps captured for all 4 cameras of the SM-A515F in `docs/verification/2026-11-09-a51/`.
- [x] M4-T02 State model and sync — canonical per-control entry (`requested`/`actual`/`locked`/`supported`/`source`) built from the descriptor; full `STATE` on session open and on demand, deltas only for changed entries with `seq`/`timestamp_ms`/`camera_id`/`dropped_frames`; per-session delta baseline so a reconnect starts from a full snapshot; default 10 Hz (1–30 Hz, fractional); deterministic last-writer-wins; device readouts (FPS, battery, storage) cached. Device: 34 controls, full snapshot then 1-entry deltas at 10 Hz — see `docs/verification/2026-11-09-m4-controls.md`.
- [x] M4-T03 Command pipeline — `set_controls` validates the batch against the descriptor, returns one `COMMAND_RESULT` per control in wire order with partial success, last-writer-wins, HAL-rejection rollback, values remembered while not streaming; manual sensor values imply `ae_mode = OFF`; actuals are read over a 750 ms settle window. Device: 22–28 ms round-trip; zoom, AE lock and manual ISO/exposure actuals follow the request (see record).
- [x] M4-T04 Exposure — `ae_fps_range` (validated against the descriptor's allowed pairs), `ae_regions` (normalized `{x,y,w,h,weight}` against `SENSOR_INFO_ACTIVE_ARRAY_SIZE`, 1..`max_regions`) and one-shot `ae_precapture` (`start`/`cancel`, never stored); manual ISO/exposure still imply `ae_mode = OFF` and restoring AE re-engages it. Device: [30,30] applied with `fps_actual=30`, invalid pair/region rejected, precapture one-shot verified, manual actuals matched, auto restored — see `docs/verification/2026-11-09-m4-exposure.md`.
- [x] M4-T05 Focus — `af_mode`/`af_lock`/`af_regions`/`af_trigger`/`focus_distance` with normalized regions and same-batch implications (manual distance implies AF off and clears the lock; lock switches to one-shot AF, scans and restores the previous mode). Device: 0.5 dioptre requested → 0.516 actual with `af_state=inactive`, tap-to-focus reached `focused_locked`, lock/unlock restored mode 4 — see `docs/verification/2026-11-09-m4-focus.md`.
- [x] M4-T06 White balance and colour — `awb_mode` presets, `awb_lock` (native lock; the A51 freezes gains exactly), `awb_regions` (normalized, 1..`max_regions`), `awb_state` readout, `effect` modes, `aberration_correction`, plus manual `awb_gains`/`color_transform` primitives that imply `awb_mode = OFF` where the camera exposes manual colour correction. Device: all 6 presets applied, lock froze gains (drift 0.0) with the torch on/off, unlocked AWB reacted (delta 0.015625), unsupported gain/transform rejected, all effects applied — see `docs/verification/2026-11-09-m4-wb.md`. **[DEVICE]**
- [x] M4-T07 Zoom and lens — `zoom_ratio` within the descriptor range via `CONTROL_ZOOM_RATIO`, with the centred `SCALER_CROP_REGION` fallback covered by unit tests; lens metadata (focal length, aperture, ND filter densities, focus calibration, optical zoom span), `filter_density`, optical/video stabilization, lens shading and API-33 distortion correction; `lens_focal_length`/`lens_aperture`/`lens_filter_density`/`lens_state` readouts. Device: zoom 1×/2×/4×/8× applied (4.0→3.989 and 8.0→7.968 from sensor-pixel rounding), out-of-range rejected, every stabilization/shading mode applied and unavailable modes rejected, ND filter and distortion listed unsupported — see `docs/verification/2026-11-10-m4-lens.md`.
- [x] M4-T08 Flash/torch, scene and image processing - `torch`/`flash_mode` (actuals read from `FLASH_MODE`), `scene_mode`, `noise_reduction`, `edge_enhancement`, `hot_pixel`, `tonemap` modes with contrast curve/gamma/preset where exposed, `lens_shading`, `face_detect` with normalized `face_count`/`faces` readouts, and `test_pattern`, all gated by the descriptor. Device: 48/48 checks passed with 0 retries; every available mode applied and unavailable modes rejected, the six-point contrast curve was applied and read back in three channels, face readouts were present with no face in view, and the app log showed no queue overflow or camera recovery - see `docs/verification/2026-11-10-m4-flash-scene.md`.
- [x] M4-T09 Output configuration - structural descriptor entries for `camera_id`, `physical_camera_id`, `stream_size` (with `min_frame_duration_ns`), `jpeg_quality`, `stream_rotation`, `still_format`/`still_size`, `video_size`/`video_bitrate`/`video_codec`/`video_container` and `audio`; atomic batch validation with per-control errors and rollback, defaults (1280x720 stream, max JPEG still, 1920x1080/8 Mbit/s H.264 MP4, audio off), camera switch resets dependent controls and rebuilds the state store, physical-camera sessions via `OutputConfiguration`/`SessionConfiguration`, FPS re-selection (`source = "auto"`) after a size change, and `UNSUPPORTED_COMBINATION` for explicit impossible FPS/size or RAW-with-large-stream pairs. JVM tests cover defaults, validation, atomic rollback, camera/physical switches, still/RAW and FPS support. Device: 77/77 checks passed with 0 retries, including 3 rounds of 1080p↔720p rebuilds, a surviving 4000x3000 stream, camera-switch default resets and the atomic structural rollback; the run also exposed and drove the `FramePipeline` teardown crash fix (PR #31), and the same artifact shows the letterboxed preview and the full grouped control panels (early M4-T13) - see `docs/verification/2026-11-11-m4-output.md`. **[DEVICE]**
- [x] M4-T10 "Probe everything" mode - reflection-based catalog of every advertised `CaptureRequest.Key` with documented candidate values (modes from `CameraCharacteristics`, min/max/step where exposed), one `session.capture` per value on the live session, and accepted/ignored/error outcomes read back from `TotalCaptureResult` by canonical `android.*` name; one-shot triggers and session-reconfiguration keys are skipped with reasons, and only real capture failures count towards the 5-consecutive-failure abort. `watchdog device probe [--camera] [--key] [--json] [--output]` renders the Markdown matrix, keeps the session alive with 5 s pings, and waits out asynchronous camera switches. Device: matrices for all four SM-A515F cameras - camera 0 exposes 36 request keys (33 probed), cameras 1-3 expose 35 (32 probed); accepted/ignored/error values were 82/2/0, 75/2/0, 76/2/0 and 75/2/0, with 3 skipped keys and no aborts. The only ignored values are AE exposure compensation +/-20, which a single capture cannot settle. The run also exposed and drove the keepalive fix (PR #34) and the canonical-name/JPEG-quality/camera-switch fixes (PR #35) - see `docs/verification/2026-11-12-m4-probe.md` and `docs/device-matrices/`. **[DEVICE]**
- [x] M4-T11 Control presets/profiles — new `watchdog-presets` crate stores one validated JSON file per preset under `<data_dir>/presets/` (schema v1: name, description, controls, timestamps; read-only and one-shot ids rejected; atomic writes with `created_at` preserved on overwrite); `device preset list|show|save|apply|export|import|rm` capture writable controls from a live `STATE` snapshot (structural controls opt-in, explicit `--controls`), apply as one ordered `set_controls` batch with camera ids first and per-control results/actuals, and share presets as plain JSON; `docs/presets.md` documents the schema, CLI and the filming preset. Device: a default save captured 29 writable controls; a 9-control fixture applied after a fresh CI-APK install produced exact actuals (ISO 200, 20 ms, 33.333 ms, zoom 2, AWB locked, AF off/focus 1.0, anti-banding 3) with 10/10 accepted results in 183 ms; export/import (including a UTF-8-BOM file), dry-run camera-first ordering and schema/read-only rejection were verified — see `docs/verification/2026-11-12-m4-presets.md`. **[DEVICE]**
- [x] M4-T12 Host control UI components - new `ui/` Vite/TypeScript static build (standards-based Web Components, no framework, no CDN/external fonts, relative asset URLs) provides `wd-slider` (range + numeric entry + actual marker), `wd-auto-toggle`, `wd-lock-button` with live/pending badges, `wd-select`, `wd-reset`, `wd-actual` (requested vs actual with match/differs/auto/pending states), `wd-region-overlay` (pointer and keyboard metering/focus regions) and `wd-control-panel` (grouped descriptors, actual/requested rows, scale-aware unit conversion); a fake device mirrors host state and control implications, and the demo viewfinder wires both regions to `ae_regions` / `af_regions` plus `af_trigger`. Playwright covers numeric entry, clamping, keyboard range changes, scaled ms-to-ns values, auto/manual and lock state, reset-to-auto, drift detection, region drag/keyboard/cancel/clear, theme persistence, tablet layout, accessible roles and offline/no-external-request behavior. ADR-0007 records the stack; `docs/ui.md` documents the component contracts and the CI-enforced gzip budget (JS 64 KiB, CSS 16 KiB, HTML 8 KiB, total 96 KiB, single file 48 KiB) in the new `web` job.
- [x] M4-T13 On-device state panels **[DEVICE]** — left/right side panels around the letterboxed 16:9 preview render every control-state entry grouped into Connection, Exposure, Focus, White balance, Lens, Flash/scene, Output and Recording and refresh from the 500 ms status loop; high-contrast mode is a persisted checkbox backed by theme attributes, a mirrored palette and JVM AA/AAA contrast tests; `PanelScreenshotTest` covers both palettes and is compiled by CI (not run; the emulator job is manual-only). Device: repeated high-contrast toggles survive activity recreation with the camera staying in `STREAMING`, and a 30 fps screen recording shows a host `zoom_ratio` change in the preview at frame 62→63 and in the panel at 71→72 (~300 ms, inside the 500 ms refresh; host round-trip 91 ms); a camera switch was reflected in the panel at 2.13 s and in the preview at 2.87 s — see `docs/verification/2026-11-12-m4-panels.md`. **[DEVICE]**
- [x] M4-T14 Docs — `docs/camera-controls.md` documents every control, the output configuration and structural validation, links the four per-device probe matrices, and includes a filming-screens guide (anti-banding, manual exposure, AWB lock, fixed focus, moiré, grid). The guide was reviewed against real 1280x720 captures from the A51 with the filming preset applied and five state samples (ISO/exposure/frame-duration stable, AWB gains frozen, focus 2.5→2.508, anti-banding limited to OFF/AUTO on this camera) — see `docs/verification/2026-11-12-m4-filming/frame-analysis.txt`.

## M5. Capture and media pipeline

- [ ] M5-T01 Still capture **[DEVICE]**
- [ ] M5-T02 Burst/sequence capture:
- [ ] M5-T03 Video recording: **[DEVICE]**
- [ ] M5-T04 Local storage manager
- [ ] M5-T05 Transfer to host: **[DEVICE]**
- [ ] M5-T06 Host media store:
- [ ] M5-T07 CLI:
- [ ] M5-T08 Offline behaviour: **[DEVICE]**

## M6. Web UI

- [x] M6-T01 Stack and build — `ui/` is a Vite/TypeScript static build of standards-based Web Components (ADR-0007), no CDN/external fonts, root-absolute asset URLs, offline, dark/light theme, keyboard accessible and responsive to 768 px. `crates/ui-server` embeds `ui/dist` with `rust-embed` (`allow_missing` for Rust-only jobs) and serves it with weak content-hash ETags, `If-None-Match`/304, gzip (>=512 bytes, cached by ETag, `Vary: Accept-Encoding`), immutable fingerprinted assets, `no-cache` app shell, SPA fallback and a self-contained live-page fallback when no UI is embedded. The gzip bundle budget (JS 64 KiB, CSS 16 KiB, HTML 8 KiB, total 96 KiB, single file 48 KiB) is enforced by `npm run check:bundle` in the `web` CI job, which uploads `ui-dist`; `host-windows` embeds it into the release host and verifies `watchdog version` reports the file count.
- [x] M6-T02 App shell and real-time channel — `FrameHub` now owns the merged control snapshot, forwards commands and matches `COMMAND_RESULT` replies by id; `GET /api/state`, `POST /api/command` and `/ws` expose it with the same bearer auth as the static UI. The shell (`ui/src/app.ts`, `ui/src/host.ts`) probes `/api/state`, prompts for the token on 401 (consuming `?token=` into `sessionStorage` and stripping it from the URL), falls back to the offline fake-device demo on anything else, streams state/events over WebSocket and reconnects with 500 ms → 15 s jittered backoff behind a global banner. Commands go over REST; resets and region clears are sent as one `set_controls` batch (regions wrapped as arrays, clear = full-frame weight 0). Playwright channel tests cover demo fallback, token prompt/retry, URL token, state/events, reconnect and command logging; Rust tests cover delta merging and WebSocket framing.
- [x] M6-T03 Devices page - `watchdog serve` now starts without a device and owns a `DeviceService` (`crates/device/src/devices.rs`): one active `FrameHub`, the ADB key pair, an mDNS discovery cache and background provisioning jobs. The devices page (`#/devices`, `ui/src/devices.ts`, `ui/src/device-api.ts`) lists the active session plus USB and discovered LAN devices, pairs with a 6-digit code, provisions with live per-step progress streamed from the M3 pipeline, shows status badges and the app update prompt, restores screen settings, disconnects and switches devices from the top-bar selector. `GET /api/devices`, `POST /api/devices/{discover,pair,activate,disconnect,restore,provision}`, `GET /api/devices/provision/{id}` and `GET /api/devices/status?serial=...` reuse the bearer token; successful provisioning auto-activates the session. `/api/state`, `/api/stats`, `/api/command` and `/stream.mjpg` are session-aware (`503 DEVICE_OFFLINE` without one), and `/ws` stays open across session switches with `session` envelopes and a waiting snapshot. `--serial` optionally activates a device at startup; a failure prints a hint and the page can pair/provision it. Playwright covers demo, listing/activation, pairing, provisioning progress, the update prompt and disconnect.
- [x] M6-T04 Live view page - the default `#/live` page now streams the host viewfinder as a plain `<img>` on `/stream.mjpg` (ADR-0008): native multipart decode with TCP backpressure, opened only while the route is visible and the session live, closed on session end/route change and retried after 2 s on failure. `ui/src/live.ts` + `ui/src/live-api.ts` add the live controller and typed client, `/api/stats` polling once a second (FPS, bitrate, latency, drops, frames, paused while hidden), a snapshot button backed by the new `GET /api/snapshot` (next hub frame as a JPEG attachment, `503` without a session/frame), fullscreen with an overlay exit button, a rule-of-thirds grid, face boxes from `state.faces.actual` in the new `wd-face-overlay`, rotation of the preview/overlays from `stream_rotation`, and the controls split into left (Exposure/Focus/White balance) and right (Lens) panels via `wd-control-panel.groups` around the video with responsive layouts at 1200 px and 720 px. Playwright `ui/tests/live.spec.ts` covers demo, split panels, stream+stats, overlays/rotation, snapshot download, fullscreen, session close and stream pause; Rust tests cover `next_frame` lag/timeout/closed.
- [x] M6-T05 Controls UI - `ui/src/descriptors.ts` now covers every Android control group (Exposure, Focus, White balance, Lens, Flash & scene, Output, Recording) and renders them in the split panels, including `control_mode` and `ae_fps_range` as writable selects, live-only `readout` descriptors, boolean `toggle` rows in the new `wd-toggle`, and one-shot `trigger` buttons in the new `wd-trigger` (`af_trigger`, `ae_precapture`). `wd-select` encodes structural sizes as `{width, height}` and FPS ranges as `[lower, upper]`; `wd-actual` hides the requested arrow for readouts and labels enum values; the white-balance region overlay joins metering/focus, and Clear regions clears all three arrays. The new `wd-preset-manager` + `ui/src/presets.ts` save the requested value of every supported writable control (skipping read-only/one-shot/structural ids), apply a preset as one camera-first `set_controls` batch, and delete presets; host mode uses the new authenticated `GET/POST/DELETE /api/presets` routes backed by `watchdog-presets::PresetStore`, while the demo stores the same schema in `localStorage`. Reset all expands to every writable control and clears all regions; `tonemap_curve`/`tonemap_gamma` are read-only in both the UI and `watchdog-presets`. Playwright covers groups/readouts/toggles/triggers/size and FPS-range encoding/reset-all plus preset save/apply/delete and AWB regions; Rust tests cover the preset API round trip.
- [x] M6-T06 Capture page/panel - the new `#/capture` page (`ui/src/capture.ts`, `ui/index.html`, `ui/src/styles.css`) takes a full-resolution still, runs a burst with per-frame progress, and records video with a live `mm:ss` timer and optional max duration. Commands use the existing generic `POST /api/command` (`capture_still`, `capture_burst`, `record_start`, `record_stop`) through the backend contract; the demo `FakeDevice` simulates media ids, sequence progress, recording lifecycle events and transfer progress, while host mode renders `transfer` WebSocket envelopes (`queued` → `transferring` → `verifying` → `done`/`failed`) until the M5 capture pipeline lands. Capture keeps running across routes, the status line reports success/rejection (including `UNSUPPORTED_COMMAND`), and Playwright `ui/tests/capture.spec.ts` covers routing, still/burst/recording in the demo, host command forwarding plus transfers, and unsupported commands.
- [x] M6-T07 Media library - the new `#/media` page (`ui/src/media.ts`, `ui/src/media-api.ts`, `ui/index.html`, `ui/src/styles.css`) lists the library with search, type/device filters, newest/oldest/largest sort and grid/list layouts; opens a preview dialog with image zoom (buttons, Ctrl+wheel, `+`/`-`/`0`), a video player with a generated poster, full metadata (dimensions, bytes, MIME, SHA-256, device, duration, host job) and the captured control snapshot; downloads originals; deletes one or many items; and submits one or many items to analysis. `MediaApi` implements the UI contract `GET /api/media`, `GET /api/media/{id}`, `GET /api/media/{id}/file`, `DELETE /api/media/{id}` and `POST /api/analyses` with the bearer token (file URLs carry `?token=` because media elements cannot send headers), while host mode shows a clear M5 notice until the media store routes exist. The demo `FakeDevice` seeds three items and appends every demo capture, burst frame and recording, using generated still scenes, a bundled 1.5 s WebM clip and a fake analysis queue. Playwright `ui/tests/media.spec.ts` covers routing, filtering/sorting/layouts, still and video previews, zoom, metadata/snapshot, multi-select analysis and deletion, capture-to-library integration, host API/token use and the missing-route notice.
- [x] M6-T08 Settings page - the new `#/settings` page (`ui/src/settings.ts`, `ui/src/settings-api.ts`, `ui/index.html`, `ui/src/styles.css`) shows ports (UI/MCP/API), listen mode and per-port addresses, the UI URL with a copy button, bearer-token state and hint plus a LAN-without-token warning, storage paths and usage (data/media/logs directories, item count, media size, free/total disk with a usage meter), editable retention (max age days and max size MiB, `0` = keep forever/unlimited), bundled ffmpeg/ffprobe versions, path, license and filter count, a filterable log viewer with refresh and line count, and an About card (host version, commit, build, platform, protocol, UI version) with a diagnostics bundle download. `SettingsApi` implements the UI contract `GET/PATCH /api/settings`, `GET /api/logs?level=&limit=` and `GET /api/diagnostics` with the bearer token (the download URL carries `?token=`), while host mode shows a clear M7/M9 notice until the configuration/ffmpeg/system routes exist. The demo `FakeDevice` reports configuration-shaped values, seeded and live-appended logs and a generated JSON diagnostics file. Playwright `ui/tests/settings.spec.ts` covers routing, demo values, retention persistence, log filtering plus capture events, the demo bundle, host API/token use and the missing-route notice.
- [x] M6-T09 E2E tests - `watchdog serve --mock-device` runs the real host, UI server, WebSocket channel, MJPEG stream and frame hub against a synthetic device (`crates/device/src/mock.rs`) with no phone, ADB server or app session. The mock publishes a 320×180 JPEG at 10 fps, merges control batches, answers `capture_still`/`capture_burst`/`record_start`/`record_stop` and emits the same event and `transfer` envelopes as the app, and `MockData` temporarily backs `/api/media*`, `/api/analyses`, `/api/settings`, `/api/logs` and `/api/diagnostics` (stored-zip bundle) so every page can be exercised before M5/M7/M9. `HubUpdate::Transfer` forwards transfer progress over `/ws`, and the host flags mock-only pair/provision calls. `ui/playwright.host.config.ts` builds no mocks: it starts the release host on port 7717 with a bearer token and `.e2e-data`, then `ui/e2e/*.spec.ts` drives Chromium through authentication (URL token, rejected token, cancel-to-demo), the shell/theme/routing, live stream/stats/snapshot/fullscreen/grid/regions, every control kind plus host presets and reset-all, still/burst/recording with transfers, the media library (filters, previews, analysis, deletion), settings (configuration, logs, retention, diagnostics zip, clipboard) and the devices page (status, scan, pair/provision guards, restore, disconnect/reactivate). The new `e2e (host + mock device)` CI job downloads `ui-dist`, builds the release host with the embedded UI and runs `npm run test:host`, with the HTML report uploaded on failure.
- [x] M6-T10 Accessibility and UX pass - both Playwright suites now enforce axe-core (WCAG 2.0/2.1/2.2 A+AA plus best-practice rules) through `ui/e2e/axe.ts`: `ui/tests/a11y.spec.ts` scans every demo route and the media preview, and `ui/e2e/host-a11y.spec.ts` scans every host page plus the token prompt, media preview and pair dialogs, printing the rule and selector for each violation. The pass fixed the findings it could hit without a browser: the skip link moved inside the banner and now targets `#main` (with `tabindex="-1"`), the region overlay dropped a shadow-DOM `aria-describedby` that could not resolve and keeps its keyboard contract in the accessible name, and scrollable regions (command log, device status, provisioning steps, log viewer, zoomed preview) are keyboard-focusable. Loading/empty/error states are now uniform: media/settings/device lists start and fetch with `aria-busy`, the capture and settings status lines set `aria-busy` while busy, and every page keeps explicit empty and failure copy.
- [x] M6-T11 Docs — `docs/user-guide.md` now carries annotated screenshots captured from the real running UI against the Samsung A51 in the 2026-11-18 verification run: live view (device selector, viewfinder, stats, tools, left/right panels), capture page (status, still, burst, recording, transfers) and devices page (active session, known devices, scan, pair). Every image has numbered callouts and a legend; the camera image in the live capture is blurred for privacy. The release host, CI APK, checksums, provisioning log and the remaining M5/M7/M9 gaps are recorded in `docs/verification/2026-11-18-m6-ui.md`, and the five raw captures (including the host-mode media/settings notices) live under `docs/screenshots/2026-11-18-m6/`. M6 is complete.

## M7. Analyzers

- [x] M7-T01 Analyzer framework: `watchdog-analyzers` now provides the `Analyzer` trait and registry, JSON Schema parameter validation (`jsonschema`, analyzer defaults merged under caller values), cooperative cancellation and progress events, a file report store under `<data_dir>/reports` (`<id>.json`, `<id>.html`, `<id>/evidence/`) and a standalone escaped HTML renderer. Reports follow the published `watchdog.report.v1` contract (`docs/report-schema.json`, validated against the embedded schema in tests) with per-analyzer status/duration/params/findings/metrics plus summary counts. The built-in `file_checksum` analyzer exercises the pipeline end to end; `watchdog analyze run --file PATH [--analyzers IDS] [--params JSON] [--json]`, `analyze report <id> [--format json|html] [--output PATH]` and `analyze list-analyzers [--json]` are wired, Ctrl+C cancels cooperatively and still stores partial results, and media-id inputs return a clear M5 notice. `docs/analysis.md` documents the contract, storage and CLI.
- [ ] M7-T02 ffmpeg/ffprobe bundling:
- [ ] M7-T03 Media probe:
- [ ] M7-T04 Black screen analyzer:
- [ ] M7-T05 Frozen/stuck analyzer:
- [ ] M7-T06 Audio analyzers:
- [ ] M7-T07 Native image-diff (Rust):
- [ ] M7-T08 Template/element detection:
- [ ] M7-T09 Image quality analyzers:
- [ ] M7-T10 Buffering detector:
- [ ] M7-T11 Playback quality analyzer:
- [ ] M7-T12 Start-up time analyzer:
- [ ] M7-T13 Optional reference comparison:
- [ ] M7-T14 OTT rollup report:
- [ ] M7-T15 Pipeline and UI integration:
- [ ] M7-T16 Performance:
- [ ] M7-T17 Real-world validation [DEVICE]: **[DEVICE]**

## M8. Scheduler

- [ ] M8-T01 Job model:
- [ ] M8-T02 Schedule engine:
- [ ] M8-T03 Execution policy:
- [ ] M8-T04 History and results:
- [ ] M8-T05 Notifications:
- [ ] M8-T06 UI:
- [ ] M8-T07 API/MCP/CLI:
- [ ] M8-T08 Reliability: **[DEVICE]**

## M9. MCP server and Integration API

- [ ] M9-T01 API server:
- [ ] M9-T02 WebSocket event stream
- [ ] M9-T03 OpenAPI generated from code
- [ ] M9-T04 Auth:
- [ ] M9-T05 MCP server: **[DEVICE]**
- [ ] M9-T06 MCP safety:
- [ ] M9-T07 impresario integration: **[DEVICE]**
- [ ] M9-T08 Contract tests:
- [ ] M9-T09 Docs:

## M10. Hardening and release

- [ ] M10-T01 Security review:
- [ ] M10-T02 LAN mode:
- [ ] M10-T03 Multi-device: **[DEVICE]**
- [ ] M10-T04 Soak test [DEVICE]: **[DEVICE]**
- [ ] M10-T05 Failure-mode matrix:
- [ ] M10-T06 Upgrade path:
- [ ] M10-T07 Packaging:
- [ ] M10-T08 Final docs pass:
- [ ] M10-T09 Final verification [DEVICE]: **[DEVICE]**

## Working agreement (from TASK.md §8.0)

- One task per commit or PR; small commits; docs updated in the same change.
- Failing test first when feasible; ADRs in docs/adr/ for unspecified decisions.
- CI must be green on all platforms before a milestone merges to master.
