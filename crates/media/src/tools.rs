//! Bundled FFmpeg/ffprobe discovery, extraction and integrity verification.
//!
//! Release hosts embed a per-platform `.tar.gz` produced by
//! `scripts/ffmpeg/build.sh` (see `docs/ffmpeg-build.md`). The archive is
//! verified against the SHA-256 baked in at build time, then extracted under
//! `<data_dir>/tools/ffmpeg/<version>-<target>/` with every file checked
//! against the manifest inside the archive. Debug builds can point at a local
//! installation with `WATCHDOG_FFMPEG_DIR`/`WATCHDOG_FFMPEG`, and a system
//! `ffmpeg` on `PATH` is the last-resort fallback for development.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tar::Archive;
use watchdog_core::error::{ErrorCode, Result, WatchdogError};

/// Manifest file inside the bundled archive.
const MANIFEST_NAME: &str = "manifest.json";
/// Marker written after a fully verified extraction.
const COMPLETE_MARKER: &str = ".complete";
/// Upper bound for the manifest, which is small JSON.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Filters the M7 analyzers depend on; `watchdog doctor` reports any missing.
pub const REQUIRED_FILTERS: &[&str] = &[
    "blackdetect",
    "ebur128",
    "freezedetect",
    "psnr",
    "scdet",
    "signalstats",
    "silencedetect",
    "ssim",
];

/// Metadata baked into the host binary by `build.rs`.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedFfmpeg {
    /// Raw `.tar.gz` bytes.
    pub archive: &'static [u8],
    /// Expected SHA-256 of `archive`, recorded by CI.
    pub sha256: &'static str,
    /// FFmpeg version, e.g. `8.1.4`.
    pub version: &'static str,
    /// Platform id, e.g. `windows-x86_64`.
    pub target: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/embedded_ffmpeg.rs"));

/// Where the resolved tools came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolOrigin {
    /// Extracted from the archive embedded in this binary.
    Embedded,
    /// `ffmpeg_path` from the configuration (debug builds only).
    Override,
    /// `WATCHDOG_FFMPEG_DIR` or `WATCHDOG_FFMPEG` (debug builds only).
    Environment,
    /// A system installation found on `PATH`.
    Path,
}

impl ToolOrigin {
    /// Stable lowercase label used by `watchdog doctor`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Embedded => "embedded",
            Self::Override => "config-override",
            Self::Environment => "environment",
            Self::Path => "PATH",
        }
    }
}

impl std::fmt::Display for ToolOrigin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Resolved ffmpeg/ffprobe pair plus provenance.
#[derive(Debug, Clone)]
pub struct FfmpegTools {
    /// Absolute path to `ffmpeg`.
    pub ffmpeg: PathBuf,
    /// Absolute path to `ffprobe`.
    pub ffprobe: PathBuf,
    /// Version baked into the bundle, when the tools are embedded.
    pub bundled_version: Option<String>,
    /// Target baked into the bundle, when the tools are embedded.
    pub bundled_target: Option<String>,
    /// Where the pair came from.
    pub origin: ToolOrigin,
}

impl FfmpegTools {
    /// First line of `ffmpeg -version`.
    pub fn ffmpeg_version(&self) -> Result<String> {
        tool_version(&self.ffmpeg)
    }

    /// First line of `ffprobe -version`.
    pub fn ffprobe_version(&self) -> Result<String> {
        tool_version(&self.ffprobe)
    }

    /// Filter names reported by `ffmpeg -filters`, in output order.
    pub fn available_filters(&self) -> Result<Vec<String>> {
        let output = Command::new(&self.ffmpeg)
            .args(["-hide_banner", "-filters"])
            .output()
            .map_err(|e| command_error(&self.ffmpeg, e))?;
        if !output.status.success() {
            return Err(WatchdogError::new(
                ErrorCode::IoError,
                format!(
                    "{} -filters failed with {}",
                    self.ffmpeg.display(),
                    output.status
                ),
            ));
        }
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(parse_filters(&text))
    }

    /// Required filters that this build does not provide.
    pub fn missing_required_filters(&self) -> Result<Vec<String>> {
        let available = self.available_filters()?;
        Ok(REQUIRED_FILTERS
            .iter()
            .filter(|required| !available.iter().any(|name| name == *required))
            .map(|name| (*name).to_string())
            .collect())
    }
}

/// Resolve the tools for `data_dir`.
///
/// Precedence: debug override from the config, debug environment overrides,
/// the embedded archive, then `PATH`. Release builds ignore the debug
/// overrides so a shipped host always uses its verified bundle.
pub fn resolve(data_dir: &Path, debug_override: Option<&Path>) -> Result<FfmpegTools> {
    #[cfg(debug_assertions)]
    {
        if let Some(path) = debug_override {
            return from_ffmpeg_binary(path, ToolOrigin::Override);
        }
        if let Some(dir) = env::var_os("WATCHDOG_FFMPEG_DIR") {
            return from_tools_dir(Path::new(&dir), ToolOrigin::Environment);
        }
        if let Some(path) = env::var_os("WATCHDOG_FFMPEG") {
            return from_ffmpeg_binary(Path::new(&path), ToolOrigin::Environment);
        }
    }
    #[cfg(not(debug_assertions))]
    let _ = debug_override;

    if let Some(embedded) = EMBEDDED_FFMPEG {
        return ensure_extracted(
            data_dir,
            embedded.archive,
            embedded.sha256,
            embedded.version,
            embedded.target,
        );
    }
    if let Some(tools) = find_on_path()? {
        return Ok(tools);
    }
    Err(WatchdogError::new(
        ErrorCode::NotFound,
        "no ffmpeg/ffprobe available: this build has no embedded tools and none were found on PATH",
    )
    .with_hint(
        "use a release build (which embeds the tools) or, for development, set WATCHDOG_FFMPEG_DIR to a directory containing ffmpeg and ffprobe",
    ))
}

fn ensure_extracted(
    data_dir: &Path,
    archive: &[u8],
    expected_sha256: &str,
    version: &str,
    target: &str,
) -> Result<FfmpegTools> {
    let actual = sha256_hex(archive);
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(WatchdogError::new(
            ErrorCode::MediaIntegrityMismatch,
            format!("embedded ffmpeg archive hash {actual} does not match the build-time hash"),
        )
        .with_hint("the watchdog binary is corrupted; reinstall it from the official release"));
    }

    let root = data_dir.join("tools").join("ffmpeg");
    let dir_name = format!("{version}-{target}");
    let destination = root.join(&dir_name);
    let marker = destination.join(COMPLETE_MARKER);
    if marker.is_file()
        && fs::read_to_string(&marker)
            .is_ok_and(|value| value.trim().eq_ignore_ascii_case(expected_sha256))
    {
        return tools_from_dir(&destination, Some(version), Some(target));
    }

    fs::create_dir_all(&root).map_err(|e| fs_error(&root, e))?;
    if destination.exists() {
        fs::remove_dir_all(&destination).map_err(|e| fs_error(&destination, e))?;
    }
    let staging = root.join(format!(".{dir_name}.tmp-{}", std::process::id()));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| fs_error(&staging, e))?;
    }
    fs::create_dir_all(&staging).map_err(|e| fs_error(&staging, e))?;

    extract_archive(archive, version, target, &staging)?;
    fs::write(staging.join(COMPLETE_MARKER), expected_sha256)
        .map_err(|e| fs_error(&staging.join(COMPLETE_MARKER), e))?;

    if let Err(error) = fs::rename(&staging, &destination) {
        let _ = fs::remove_dir_all(&staging);
        // A concurrent extraction may have won the race; reuse its result.
        if !marker.is_file() {
            return Err(fs_error(&destination, error));
        }
    }
    tools_from_dir(&destination, Some(version), Some(target))
}

fn extract_archive(archive: &[u8], version: &str, target: &str, staging: &Path) -> Result<()> {
    let decoder = GzDecoder::new(Cursor::new(archive));
    let mut tarball = Archive::new(decoder);
    let mut entries = tarball.entries().map_err(invalid_archive(
        "embedded ffmpeg archive is not a valid tar.gz",
    ))?;

    // The manifest is the first member so the rest of the archive can be
    // streamed once: every payload entry is checked against it as it arrives.
    let manifest: Manifest = {
        let mut entry = entries
            .next()
            .transpose()
            .map_err(invalid_archive("embedded ffmpeg archive is truncated"))?
            .ok_or_else(|| integrity("embedded ffmpeg archive is empty"))?;
        let name = entry
            .path()
            .map_err(invalid_archive("cannot read the first archive entry path"))?
            .to_string_lossy()
            .into_owned();
        if name != MANIFEST_NAME {
            return Err(integrity(format!(
                "embedded ffmpeg archive must start with {MANIFEST_NAME}, found {name}"
            )));
        }
        if entry.size() > MAX_MANIFEST_BYTES {
            return Err(integrity("embedded ffmpeg manifest is unreasonably large"));
        }
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .map_err(invalid_archive("cannot read the embedded ffmpeg manifest"))?;
        serde_json::from_str(&text).map_err(|e| {
            WatchdogError::new(
                ErrorCode::MediaIntegrityMismatch,
                "embedded ffmpeg manifest is malformed",
            )
            .with_source(e)
        })?
    };

    if manifest.version != version || manifest.target != target {
        return Err(integrity(format!(
            "embedded ffmpeg manifest is {}-{}, expected {version}-{target}",
            manifest.version, manifest.target
        )));
    }
    if manifest.files.is_empty() {
        return Err(integrity("embedded ffmpeg manifest lists no files"));
    }

    let mut expected = HashMap::new();
    for file in &manifest.files {
        safe_member_path(&file.path)?;
        if expected.insert(file.path.as_str(), file).is_some() {
            return Err(integrity(format!(
                "embedded ffmpeg manifest lists {} more than once",
                file.path
            )));
        }
    }

    let mut seen = HashSet::new();
    for entry in entries {
        let mut entry = entry.map_err(invalid_archive("embedded ffmpeg archive is truncated"))?;
        let name = entry
            .path()
            .map_err(invalid_archive("cannot read an archive entry path"))?
            .to_string_lossy()
            .into_owned();
        let relative = safe_member_path(&name)?;
        let expected_file = expected.get(name.as_str()).copied().ok_or_else(|| {
            integrity(format!(
                "embedded ffmpeg archive contains unexpected file {name}"
            ))
        })?;
        if !entry.header().entry_type().is_file() {
            return Err(integrity(format!(
                "embedded ffmpeg archive entry {name} is not a regular file"
            )));
        }
        if entry.size() != expected_file.size {
            return Err(integrity(format!(
                "embedded ffmpeg archive entry {name} has size {}, expected {}",
                entry.size(),
                expected_file.size
            )));
        }
        if !seen.insert(name.clone()) {
            return Err(integrity(format!(
                "embedded ffmpeg archive contains {name} more than once"
            )));
        }
        let destination = staging.join(&relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|e| fs_error(parent, e))?;
        }
        let mut writer = HashingWriter::new(
            fs::File::create(&destination).map_err(|e| fs_error(&destination, e))?,
        );
        io::copy(&mut entry, &mut writer).map_err(|e| fs_error(&destination, e))?;
        let (digest, size) = writer.finish();
        if size != expected_file.size || !digest.eq_ignore_ascii_case(&expected_file.sha256) {
            return Err(integrity(format!(
                "embedded ffmpeg file {name} failed verification (size {size}, sha256 {digest})"
            )));
        }
        #[cfg(unix)]
        {
            if name.starts_with("bin/") {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&destination, fs::Permissions::from_mode(0o755))
                    .map_err(|e| fs_error(&destination, e))?;
            }
        }
    }

    for file in &manifest.files {
        if !seen.contains(&file.path) {
            return Err(integrity(format!(
                "embedded ffmpeg archive is missing {}",
                file.path
            )));
        }
    }
    Ok(())
}

fn invalid_archive(message: &'static str) -> impl FnOnce(io::Error) -> WatchdogError {
    move |error| {
        WatchdogError::new(
            ErrorCode::MediaIntegrityMismatch,
            format!("{message}: {error}"),
        )
        .with_source(error)
    }
}

/// Parse `ffmpeg -filters` output.
///
/// Rows are `FLAGS NAME SIGNATURE DESCRIPTION`, but the flag column width
/// changed in FFmpeg 8 (`TSC` became `TS`/`.S`). Header and legend rows never
/// have an input/output signature, so keying on the `->` token works for both.
fn parse_filters(text: &str) -> Vec<String> {
    let mut filters = Vec::new();
    for line in text.lines() {
        let mut fields = line.split_whitespace();
        let _flags = fields.next();
        let name = fields.next().unwrap_or_default();
        let signature = fields.next().unwrap_or_default();
        if name.is_empty() || !signature.contains("->") {
            continue;
        }
        filters.push(name.to_string());
    }
    filters
}

fn from_tools_dir(dir: &Path, origin: ToolOrigin) -> Result<FfmpegTools> {
    let ffmpeg = dir.join(exe_name("ffmpeg"));
    let ffprobe = dir.join(exe_name("ffprobe"));
    if !ffmpeg.is_file() || !ffprobe.is_file() {
        return Err(WatchdogError::new(
            ErrorCode::NotFound,
            format!("{} does not contain both ffmpeg and ffprobe", dir.display()),
        )
        .with_hint("point WATCHDOG_FFMPEG_DIR at the directory that holds both binaries"));
    }
    Ok(FfmpegTools {
        ffmpeg,
        ffprobe,
        bundled_version: None,
        bundled_target: None,
        origin,
    })
}

fn from_ffmpeg_binary(path: &Path, origin: ToolOrigin) -> Result<FfmpegTools> {
    if !path.is_file() {
        return Err(WatchdogError::new(
            ErrorCode::NotFound,
            format!("ffmpeg override does not exist: {}", path.display()),
        )
        .with_hint("set ffmpeg_path / WATCHDOG_FFMPEG to an existing ffmpeg binary"));
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let ffprobe = parent.join(exe_name("ffprobe"));
    if !ffprobe.is_file() {
        return Err(WatchdogError::new(
            ErrorCode::NotFound,
            format!("ffprobe is missing next to {}", path.display()),
        )
        .with_hint("put ffprobe in the same directory as the overridden ffmpeg"));
    }
    Ok(FfmpegTools {
        ffmpeg: path.to_path_buf(),
        ffprobe,
        bundled_version: None,
        bundled_target: None,
        origin,
    })
}

fn tools_from_dir(dir: &Path, version: Option<&str>, target: Option<&str>) -> Result<FfmpegTools> {
    let ffmpeg = dir.join("bin").join(exe_name("ffmpeg"));
    let ffprobe = dir.join("bin").join(exe_name("ffprobe"));
    if !ffmpeg.is_file() || !ffprobe.is_file() {
        return Err(integrity(format!(
            "extracted ffmpeg tools at {} are incomplete",
            dir.display()
        )));
    }
    Ok(FfmpegTools {
        ffmpeg,
        ffprobe,
        bundled_version: version.map(str::to_string),
        bundled_target: target.map(str::to_string),
        origin: ToolOrigin::Embedded,
    })
}

fn find_on_path() -> Result<Option<FfmpegTools>> {
    let Some(path) = env::var_os("PATH") else {
        return Ok(None);
    };
    for dir in env::split_paths(&path) {
        let ffmpeg = dir.join(exe_name("ffmpeg"));
        let ffprobe = dir.join(exe_name("ffprobe"));
        if ffmpeg.is_file() && ffprobe.is_file() {
            return Ok(Some(FfmpegTools {
                ffmpeg,
                ffprobe,
                bundled_version: None,
                bundled_target: None,
                origin: ToolOrigin::Path,
            }));
        }
    }
    Ok(None)
}

fn tool_version(binary: &Path) -> Result<String> {
    let output = Command::new(binary)
        .arg("-version")
        .output()
        .map_err(|e| command_error(binary, e))?;
    if !output.status.success() {
        return Err(WatchdogError::new(
            ErrorCode::IoError,
            format!(
                "{} -version failed with {}",
                binary.display(),
                output.status
            ),
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string);
    line.ok_or_else(|| {
        WatchdogError::new(
            ErrorCode::IoError,
            format!("{} -version produced no output", binary.display()),
        )
    })
}

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn safe_member_path(raw: &str) -> Result<PathBuf> {
    if raw.is_empty() || raw.contains('\\') {
        return Err(integrity(format!("unsafe path in ffmpeg manifest: {raw}")));
    }
    if !(raw.starts_with("bin/") || raw == "LICENSE.txt" || raw == "README.txt") {
        return Err(integrity(format!(
            "unexpected path in ffmpeg manifest: {raw}"
        )));
    }
    let path = Path::new(raw);
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(integrity(format!("unsafe path in ffmpeg manifest: {raw}")));
    }
    Ok(path.to_path_buf())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn integrity(message: impl Into<String>) -> WatchdogError {
    WatchdogError::new(ErrorCode::MediaIntegrityMismatch, message)
        .with_hint("reinstall watchdog or rebuild the bundled ffmpeg archive")
}

fn fs_error(path: &Path, error: io::Error) -> WatchdogError {
    WatchdogError::new(ErrorCode::IoError, format!("{}: {error}", path.display()))
        .with_source(error)
}

fn command_error(binary: &Path, error: io::Error) -> WatchdogError {
    WatchdogError::new(
        ErrorCode::IoError,
        format!("cannot run {}: {error}", binary.display()),
    )
    .with_source(error)
}

struct HashingWriter<W> {
    inner: W,
    hasher: Sha256,
    written: u64,
}

impl<W> HashingWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            written: 0,
        }
    }

    fn finish(self) -> (String, u64) {
        let digest = self.hasher.finalize();
        let mut out = String::with_capacity(digest.len() * 2);
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
        }
        (out, self.written)
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.hasher.update(&buf[..written]);
        self.written += u64::try_from(written).unwrap_or_default();
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[derive(Debug, Deserialize)]
struct Manifest {
    version: String,
    target: String,
    files: Vec<ManifestFile>,
}

#[derive(Debug, Deserialize)]
struct ManifestFile {
    path: String,
    size: u64,
    sha256: String,
}

#[cfg(test)]
mod tests {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use tar::{Builder, Header};
    use tempfile::TempDir;

    use super::*;

    const VERSION: &str = "8.1.4";
    const TARGET: &str = "test-x86_64";

    fn tar_bytes(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);
        for (name, body) in entries {
            let mut header = Header::new_ustar();
            header.set_path(name).expect("tar path");
            header.set_size(body.len() as u64);
            header.set_mode(if name.starts_with("bin/") {
                0o755
            } else {
                0o644
            });
            header.set_mtime(0);
            header.set_cksum();
            builder
                .append(&header, body.as_slice())
                .expect("append tar entry");
        }
        builder
            .into_inner()
            .expect("finish tar")
            .finish()
            .expect("finish gzip")
    }

    fn build_archive(files: &[(&str, &[u8])], unsafe_path: Option<&str>) -> Vec<u8> {
        let mut entries: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(name, body)| ((*name).to_string(), body.to_vec()))
            .collect();
        let mut manifest_files = Vec::new();
        for (name, body) in &entries {
            manifest_files.push(serde_json::json!({
                "path": name,
                "size": body.len(),
                "sha256": sha256_hex(body),
            }));
        }
        if let Some(path) = unsafe_path {
            manifest_files.push(serde_json::json!({
                "path": path,
                "size": 4,
                "sha256": sha256_hex(b"evil"),
            }));
        }
        let manifest = serde_json::json!({
            "tool": "ffmpeg",
            "version": VERSION,
            "target": TARGET,
            "license": "LGPL-2.1-or-later",
            "files": manifest_files,
        });
        let mut archive_entries = vec![(
            MANIFEST_NAME.to_string(),
            serde_json::to_vec(&manifest).expect("manifest json"),
        )];
        archive_entries.append(&mut entries);
        tar_bytes(&archive_entries)
    }

    fn archive_with_binaries() -> Vec<u8> {
        let ffmpeg = format!("bin/{}", exe_name("ffmpeg"));
        let ffprobe = format!("bin/{}", exe_name("ffprobe"));
        build_archive(
            &[(ffmpeg.as_str(), b"ffmpeg"), (ffprobe.as_str(), b"ffprobe")],
            None,
        )
    }

    #[test]
    fn extracts_and_verifies_the_archive() {
        let temp = TempDir::new().expect("tempdir");
        let archive = archive_with_binaries();
        let tools = ensure_extracted(
            temp.path(),
            &archive,
            &sha256_hex(&archive),
            VERSION,
            TARGET,
        )
        .expect("extract");
        assert_eq!(tools.origin, ToolOrigin::Embedded);
        assert!(tools.ffmpeg.is_file());
        assert!(tools.ffprobe.is_file());
        assert_eq!(
            fs::read(&tools.ffmpeg).expect("read ffmpeg"),
            b"ffmpeg".as_slice()
        );
        let marker = tools.ffmpeg.parent().and_then(Path::parent).expect("root");
        assert!(marker.join(COMPLETE_MARKER).is_file());
    }

    #[test]
    fn reuses_a_verified_extraction() {
        let temp = TempDir::new().expect("tempdir");
        let archive = archive_with_binaries();
        let sha = sha256_hex(&archive);
        let first = ensure_extracted(temp.path(), &archive, &sha, VERSION, TARGET)
            .expect("first extraction");
        fs::write(&first.ffmpeg, b"sentinel").expect("overwrite ffmpeg");
        let second = ensure_extracted(temp.path(), &archive, &sha, VERSION, TARGET)
            .expect("reuse extraction");
        // The marker is trusted, so the sentinel survives: this proves the
        // archive was not extracted a second time.
        assert_eq!(
            fs::read(&second.ffmpeg).expect("read sentinel"),
            b"sentinel"
        );
    }

    #[test]
    fn rejects_a_tampered_archive_hash() {
        let temp = TempDir::new().expect("tempdir");
        let archive = archive_with_binaries();
        let error = ensure_extracted(temp.path(), &archive, &"0".repeat(64), VERSION, TARGET)
            .expect_err("hash mismatch");
        assert_eq!(error.code, ErrorCode::MediaIntegrityMismatch);
    }

    #[test]
    fn rejects_tampered_payload() {
        let temp = TempDir::new().expect("tempdir");
        // Manifest claims the original body, the tar carries different bytes.
        let ffmpeg = format!("bin/{}", exe_name("ffmpeg"));
        let ffprobe = format!("bin/{}", exe_name("ffprobe"));
        let manifest = serde_json::json!({
            "tool": "ffmpeg",
            "version": VERSION,
            "target": TARGET,
            "files": [
                {"path": &ffmpeg, "size": 8, "sha256": sha256_hex(b"ffmpeg")},
                {"path": &ffprobe, "size": 7, "sha256": sha256_hex(b"ffprobe")},
            ],
        });
        let archive = tar_bytes(&[
            (
                MANIFEST_NAME.to_string(),
                serde_json::to_vec(&manifest).expect("manifest json"),
            ),
            (ffmpeg, b"tampered".to_vec()),
            (ffprobe, b"ffprobe".to_vec()),
        ]);
        let error = ensure_extracted(
            temp.path(),
            &archive,
            &sha256_hex(&archive),
            VERSION,
            TARGET,
        )
        .expect_err("tampered payload");
        assert_eq!(error.code, ErrorCode::MediaIntegrityMismatch);
    }

    #[test]
    fn parses_filter_listings_across_ffmpeg_versions() {
        // FFmpeg 7 and earlier use a three-character flag column.
        let old = "\
Filters:
 T.. = Timeline support
 TSC blackdetect       V->V       Detect video intervals that are (almost) black.
 ... ebur128           A->N       EBU R128 scanner.
";
        // FFmpeg 8 uses a two-character flag column.
        let new = "\
Filters:
  T.. = Timeline support
 .S blackdetect       V->V       Detect video intervals that are (almost) black.
 .. ebur128           A->N       EBU R128 scanner.
 TS psnr              VV->V      Calculate the PSNR between two video streams.
";
        assert_eq!(parse_filters(old), vec!["blackdetect", "ebur128"]);
        assert_eq!(parse_filters(new), vec!["blackdetect", "ebur128", "psnr"]);
    }

    #[test]
    fn rejects_unsafe_paths() {
        let temp = TempDir::new().expect("tempdir");
        let archive = build_archive(
            &[("bin/ffmpeg", b"ffmpeg"), ("bin/ffprobe", b"ffprobe")],
            Some("../escape.txt"),
        );
        let error = ensure_extracted(
            temp.path(),
            &archive,
            &sha256_hex(&archive),
            VERSION,
            TARGET,
        )
        .expect_err("unsafe path");
        assert_eq!(error.code, ErrorCode::MediaIntegrityMismatch);
        assert!(!temp.path().join("escape.txt").exists());
    }

    #[test]
    fn rejects_a_version_mismatch() {
        let temp = TempDir::new().expect("tempdir");
        let archive = archive_with_binaries();
        let error = ensure_extracted(
            temp.path(),
            &archive,
            &sha256_hex(&archive),
            "9.9.9",
            TARGET,
        )
        .expect_err("version mismatch");
        assert_eq!(error.code, ErrorCode::MediaIntegrityMismatch);
    }

    #[test]
    fn safe_paths_only_allow_payload_members() {
        assert!(safe_member_path("bin/ffmpeg").is_ok());
        assert!(safe_member_path("LICENSE.txt").is_ok());
        assert!(safe_member_path("README.txt").is_ok());
        assert!(safe_member_path("manifest.json").is_err());
        assert!(safe_member_path("bin/../escape").is_err());
        assert!(safe_member_path("/etc/passwd").is_err());
        assert!(safe_member_path("bin\\ffmpeg").is_err());
        assert!(safe_member_path("").is_err());
    }
}
