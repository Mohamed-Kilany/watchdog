# Licenses

watchdog host and app source: **MIT OR Apache-2.0**.

Third-party components are redistributed under their own licenses. This file is updated
in the same PR that adds or changes a dependency; `cargo deny check` enforces the allow
list in `deny.toml` in CI.

## Host (Rust crates)

All crates are permissive (MIT / Apache-2.0 / BSD / ISC / Zlib / Unicode-3.0) unless
noted; transitive closures are checked by cargo-deny including license *exceptions*
(e.g. `Apache-2.0 WITH LLVM-exception`).

| Component | License | Notes |
|---|---|---|
| tokio, serde, clap, thiserror, tracing, bytes, crc32fast, directories, toml, rust-embed, flate2 (M6) | MIT/Apache-2.0 | flate2 also uses zlib-rs (Zlib) |
| rustls (M2: pairing/STLS) | Apache-2.0/ISC/MIT | per its NOTICE |
| rusb / nusb (M2: USB) | MIT/Apache-2.0 | to be named when chosen (M2-ADR) |

## ffmpeg (bundled, M7)

- The host **embeds** per-OS/arch ffmpeg+ffprobe binaries; nothing downloads at user runtime.
- Pinned version: **FFmpeg 8.1.4**, built from
  <https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz>
  (SHA-256 `8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac`).
- License: **LGPL-2.1-or-later**. Builds use `--disable-gpl --disable-nonfree` and
  `--disable-autodetect`, so no GPL-only components (libx264/libx265) or other
  external codec libraries are linked. The binaries statically link the FFmpeg
  libraries.
- Rebuild recipe and exact configure flags: [ffmpeg-build.md](ffmpeg-build.md). The
  recipe is in `scripts/ffmpeg/build.sh`; CI produces `ffmpeg-<target>.tar.gz` for each
  release target.
- Corresponding source: the pinned tarball above plus this repository's recipe. The
  LGPL-2.1 text (`COPYING.LGPLv2.1`) is packaged in every archive as `LICENSE.txt` and
  extracted to the tools directory; the archive's `README.txt` states the source URL
  and checksum.
- LGPL relinking: watchdog is open source, and running the documented recipe against
  the pinned tarball rebuilds the tools from source; no proprietary component is
  combined with the FFmpeg libraries.
- Trademark: ffmpeg is a trademark of Fabrice Bellard; the builds are unmodified
  upstream code configured as documented above.

## Android app

- Kotlin stdlib (Apache-2.0), AndroidX (Apache-2.0), Camera2 (platform),
  kotlinx.coroutines (Apache-2.0). R8/ProGuard keep rules are in `android/app/proguard-rules.pro`.
- The release APK is built by CI and signed with the CI-managed key.

## Test fixtures

Generated media under `tests/fixtures/` is synthetic (ffmpeg lavfi / Pillow) and carries
no third-party rights; it is MIT/Apache-2.0 like the rest of the repo.

## Fonts and UI assets

The web UI uses system font stacks and inline SVG only — **no bundled fonts, no CDN**.

## Notices

All redistributed notices are included in each release archive under `licenses/` and in
the binary's `--version`-adjacent `licenses` command output (M10-T07).
