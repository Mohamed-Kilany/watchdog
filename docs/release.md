# Release process

> Status: skeleton (M1). Automated by `.github/workflows/release.yml` (added in M10-T07);
> this page documents the manual-checklist parts. All releases are built by CI — never by
> hand locally (TASK.md section 6).

## Build matrix

Binaries: Windows x64/arm64, macOS x64/arm64, Linux x64/arm64.
APK: `app.watchdog.remote` (release build, CI-managed signing key — secret
`ANDROID_KEYSTORE_*`). Host embeds the APK and the web UI (`rust-embed`).
ffmpeg: per-OS/arch, LGPL build produced by the documented recipe (see
[licenses.md](licenses.md)), checksummed and embedded.

Artifacts per release tag `vX.Y.Z`: 6 archives (binary + licenses + docs), APK,
checksums (`SHA256SUMS`), SBOM (SPDX), attestation notes.

## Embedded APK (M3-T12)

The host build script (`crates/device/build.rs`) compiles the release APK into the
binary when `WATCHDOG_APK` points to it, recording:

| Variable | Meaning |
|---|---|
| `WATCHDOG_APK` | Path to the release APK (required to embed). |
| `WATCHDOG_APK_VERSION_NAME` | `versionName` from `aapt2 dump badging`. |
| `WATCHDOG_APK_VERSION_CODE` | `versionCode` (integer). |
| `WATCHDOG_APK_SHA256` | Lowercase SHA-256 of the APK file. |
| `WATCHDOG_APK_SIGNER_SHA256` | Signing certificate SHA-256 from `apksigner verify --print-certs`. |

`watchdog version` prints the host version, protocol version and the embedded APK
version/code/hash/signer. CI builds the host this way in the `android` job and fails
if the printed values do not match the APK it just built.

Development builds without `WATCHDOG_APK` have no embedded APK; provisioning accepts
`--apk <path>` to install a local release/debug APK instead. Setting `WATCHDOG_APK`
before `cargo build` is the supported way to test an embedded APK locally.

## Embedded web UI (M6-T01)

The host embeds the static `ui/dist` build with `rust-embed`. Release builds copy the
files into the binary and serve them offline; debug builds read `ui/dist` from disk. If
the folder is absent (Rust-only builds), the crate compiles through `allow_missing` and
serves the minimal live page instead.

CI order:

1. `web` builds `ui/dist`, enforces the bundle budget and uploads the `ui-dist` artifact.
2. `host-windows` downloads `ui-dist` into `ui/dist`, then runs
   `cargo build --locked --release -p watchdog`.
3. The job fails unless `watchdog version` reports
   `embedded UI   <n> files from ui/dist` (and the embedded APK metadata still matches).

The `android` job also builds a debug host without the UI artifact; that build reports
`embedded UI   not embedded` and is not shipped.

## Embedded ffmpeg (M7-T02)

The `ffmpeg` job builds the LGPL ffmpeg/ffprobe pair for `linux-x86_64`,
`linux-arm64`, `windows-x86_64` and `macos-arm64` (recipe and flags in
[ffmpeg-build.md](ffmpeg-build.md)). `host-windows` downloads
`ffmpeg-windows-x86_64`, verifies its `SHA256SUMS`, exports the
`WATCHDOG_FFMPEG_ARCHIVE*` variables and builds the release host. The job then runs
`watchdog doctor` and fails unless it reports `origin embedded`, the expected
bundle version/target and all required filters. Other release targets embed the
matching archive from the same job matrix.

## Cutting a release

1. Ensure `master` is green (all CI jobs, all platforms).
2. Update `CHANGELOG.md` and `docs/verification/<date>-release.md` (final checklist on the
   **tagged artifacts**, per section 7.4 of TASK.md).
3. Tag: `git tag -s vX.Y.Z -m "watchdog vX.Y.Z" && git push origin vX.Y.Z`.
4. `release.yml` builds; verify checksums; GitHub Release is drafted automatically; review
   and publish manually.
5. Download the published artifacts, run the milestone device checklist, fill the
   verification record, and attach it (or commit it) with the release link.

## Signature/checksum verification (users)

Every release ships `SHA256SUMS`; verify with `sha256sum -c` (Linux/macOS) or
`Get-FileHash` (Windows). The APK verifies with `apksigner`/`keytool`; the host binary is
not code-signed yet — Windows SmartScreen and macOS Gatekeeper notes are documented in the
release notes (see section "OS trust notes" of each release).

## Protocol / schema compatibility matrix

Release notes include the supported protocol version and the report schema version
(`watchdog.report.v1`), and the compatibility policy (see [protocol.md](protocol.md) §9).
Breaking API changes ⇒ `/api/v2` with migration notes here.
