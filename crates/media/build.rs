//! Embeds the CI-built FFmpeg archive when `WATCHDOG_FFMPEG_ARCHIVE` is set.
//!
//! CI builds one archive per platform with `scripts/ffmpeg/build.sh`, computes
//! its SHA-256 and exports the four variables below before compiling the host.
//! Developer builds without the variable stay archive-free and fall back to
//! `WATCHDOG_FFMPEG_DIR`/PATH (see `src/tools.rs`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    for var in [
        "WATCHDOG_FFMPEG_ARCHIVE",
        "WATCHDOG_FFMPEG_ARCHIVE_SHA256",
        "WATCHDOG_FFMPEG_VERSION",
        "WATCHDOG_FFMPEG_TARGET",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let generated = match env::var("WATCHDOG_FFMPEG_ARCHIVE") {
        Ok(path) if !path.trim().is_empty() => {
            let source = Path::new(&path);
            if !source.is_file() {
                panic!(
                    "WATCHDOG_FFMPEG_ARCHIVE points to a missing file: {}",
                    source.display()
                );
            }
            println!("cargo:rerun-if-changed={}", source.display());
            let sha256 = env::var("WATCHDOG_FFMPEG_ARCHIVE_SHA256")
                .expect("WATCHDOG_FFMPEG_ARCHIVE_SHA256 must accompany WATCHDOG_FFMPEG_ARCHIVE");
            if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                panic!("WATCHDOG_FFMPEG_ARCHIVE_SHA256 must be 64 hex characters");
            }
            let version = env::var("WATCHDOG_FFMPEG_VERSION")
                .expect("WATCHDOG_FFMPEG_VERSION must accompany WATCHDOG_FFMPEG_ARCHIVE");
            let target = env::var("WATCHDOG_FFMPEG_TARGET")
                .expect("WATCHDOG_FFMPEG_TARGET must accompany WATCHDOG_FFMPEG_ARCHIVE");
            fs::copy(source, out_dir.join("ffmpeg-tools.tar.gz"))
                .unwrap_or_else(|e| panic!("cannot copy {}: {e}", source.display()));
            format!(
                "/// FFmpeg archive embedded by the build script.\n\
                 pub const EMBEDDED_FFMPEG: Option<EmbeddedFfmpeg> = Some(EmbeddedFfmpeg {{\n\
                 \x20   archive: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/ffmpeg-tools.tar.gz\")),\n\
                 \x20   sha256: {sha256:?},\n\
                 \x20   version: {version:?},\n\
                 \x20   target: {target:?},\n\
                 }});\n"
            )
        }
        _ => "/// No FFmpeg archive was embedded in this build.\n\
              pub const EMBEDDED_FFMPEG: Option<EmbeddedFfmpeg> = None;\n"
            .to_string(),
    };
    fs::write(out_dir.join("embedded_ffmpeg.rs"), generated).expect("write embedded_ffmpeg.rs");
}
