# Bundled FFmpeg

watchdog ships **ffmpeg and ffprobe 8.1.4** in every release host. Nothing is
downloaded at runtime: CI builds the pair from the pinned upstream tarball,
packs it into a deterministic `.tar.gz`, and the host embeds that archive. On
first use the archive is verified and extracted under
`<data_dir>/tools/ffmpeg/`.

The build is **LGPL-2.1-or-later**. GPL and nonfree components are disabled,
`--disable-autodetect` prevents accidental linking of distro codec libraries
(libx264, libx265, ...), and no external libraries are used at all. The exact
source, checksum and recipe are the corresponding-source offer; see
[licenses.md](licenses.md).

## Pinned source

| | |
|---|---|
| Version | `8.1.4` (2026-11-30) |
| Tarball | <https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz> |
| SHA-256 | `8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac` |
| Size | 11,782,376 bytes |
| License | LGPL-2.1-or-later (`COPYING.LGPLv2.1`) |

`scripts/ffmpeg/build.sh` verifies the checksum before configuring; a failed
download or a mismatched hash aborts the build.

## What is enabled

The component list is deliberately limited to OTT test material and the M7
analyzers. Everything else is excluded by `--disable-everything`.

| Category | Enabled |
|---|---|
| Programs | `ffmpeg`, `ffprobe` |
| Demuxers | AAC (ADTS), AVI, concat, FLAC, FLV, image2, Matroska/WebM, MP3, MPEG-PS, MPEG-TS, raw MPEG video, QuickTime/MP4, Ogg, rawvideo, WAV |
| Video decoders | AV1, H.264, HEVC, MPEG-2, MPEG-4 Part 2, MJPEG, PNG, VP8, VP9, rawvideo |
| Audio decoders | AAC, AC-3, ALAC, DCA/DTS, E-AC-3, FLAC, MP3, Opus, PCM (s16/s24/f32), TrueHD, Vorbis |
| Filters | `blackdetect`, `freezedetect`, `silencedetect`, `ebur128`, `signalstats`, `scdet`, `psnr`, `ssim`, `blend`, `tblend`, `thumbnail`, `tile`, `scale`, `format`, `fps`, `select`, `setpts`, `trim`, `crop`, `transpose`, `showinfo`, `metadata`, `astats`, `volumedetect`, `amix`, `aresample`, `anull`, `anullsrc`, `split`, `overlay`, `pad`, `setdar`, `setsar` |
| Muxers | `null`, image2, WAV, FLAC, Ogg, Matroska, WebM, Mov, MP4, MPEG-TS, rawvideo, segment |
| Encoders | MJPEG, PNG, MPEG-4, AAC, PCM s16, rawvideo, `wrapped_avframe` (evidence thumbnails/clips and `-f null` analyzer runs) |
| Bitstream filters | `aac_adtstoasc`, `extract_extradata`, `h264_mp4toannexb`, `hevc_mp4toannexb` |
| Protocols | `file`, `pipe` (network is disabled) |

Not built: network protocols, capture devices, GPL libs, `libvmaf` (documented
as unavailable in [analysis.md](analysis.md)), hardware acceleration, text
rendering. FFmpeg marks `blackframe` and `mpdecimate` as GPL-only (their
configure entries require `--enable-gpl`), so the LGPL bundle omits them;
duplicate-frame detection uses `scdet`, `freezedetect` and native frame hashing
instead.

## Building

The script needs a Unix shell. On Windows run it inside **MSYS2 MINGW64**.

```bash
FFMPEG_TARGET=linux-x86_64   bash scripts/ffmpeg/build.sh
FFMPEG_TARGET=macos-arm64    bash scripts/ffmpeg/build.sh
FFMPEG_TARGET=windows-x86_64 bash scripts/ffmpeg/build.sh   # MSYS2 MINGW64
```

| Platform | Prerequisites |
|---|---|
| Debian/Ubuntu | `build-essential nasm pkg-config zlib1g-dev` (+ `curl`, `xz-utils`, `python3`) |
| macOS | Xcode command line tools, `make`, `curl`, `python3` (AArch64 needs no nasm; `--disable-x86asm` is passed) |
| Windows | MSYS2 MINGW64 with `base-devel curl make diffutils xz python mingw-w64-x86_64-toolchain mingw-w64-x86_64-pkgconf mingw-w64-x86_64-zlib mingw-w64-x86_64-nasm` |

Output:

```text
target/ffmpeg-dist/<target>/ffmpeg-<target>.tar.gz
target/ffmpeg-dist/<target>/SHA256SUMS
```

The script verifies the result before packaging:

1. `ffmpeg -version` and `ffprobe -version` run.
2. Every filter in `REQUIRED_FILTERS` is present in `-filters`.
3. `ffprobe` reads `tests/fixtures/video/clean-4s.mp4` as `h264,320,240`.
4. `blackdetect` reports a `black_start` on the black fixture.

CI runs this matrix: `linux-x86_64`, `linux-arm64`, `windows-x86_64`,
`macos-arm64` (`ffmpeg` job in `.github/workflows/ci.yml`). The archives are
cached by target and recipe hash, verified again on a cache hit, and uploaded
as `ffmpeg-<target>`. The Windows archive is then embedded into the release
host used for verification. Other release targets use the same recipe; porting
requires only a runner with that architecture.

## Archive format

```text
manifest.json     version, target, source URL + checksum, configure line, per-file SHA-256/size
LICENSE.txt       LGPL-2.1 text
README.txt        provenance and rebuild instructions
bin/ffmpeg[.exe]
bin/ffprobe[.exe]
```

Packaging uses fixed timestamps, fixed ownership and sorted entries, so
re-packing the same binaries yields the same `.tar.gz`. `manifest.json` is the
first member so extraction can stream and verify the rest in one pass.
Different compiler/linker versions can still produce different binaries; the
recipe is reproducible, not bit-for-bit guaranteed. The archive SHA-256 is
recorded by CI and embedded in the host.

## Embedding and extraction

CI exports `WATCHDOG_FFMPEG_ARCHIVE`, `WATCHDOG_FFMPEG_ARCHIVE_SHA256`,
`WATCHDOG_FFMPEG_VERSION` and `WATCHDOG_FFMPEG_TARGET`; `crates/media/build.rs`
copies the archive into `OUT_DIR` and generates an `include_bytes!` constant.

At runtime `watchdog_media::tools::resolve`:

1. Uses the debug-only `ffmpeg_path`/`WATCHDOG_FFMPEG_DIR` override when present.
2. Verifies the embedded archive against the build-time SHA-256.
3. Extracts to `<data_dir>/tools/ffmpeg/<version>-<target>/` through a staging
   directory, checking every file hash/size from `manifest.json`; paths outside
   `bin/`, `LICENSE.txt` and `README.txt` are rejected (path-traversal
   protection).
4. Writes a `.complete` marker with the archive hash; later runs reuse the
   extraction.
5. Falls back to a system `ffmpeg` on `PATH` only when the build has no
   embedded archive (development builds).

`watchdog doctor` reports the origin, bundle version/target, binary paths,
the first `ffmpeg -version` line and whether all required filters are present.
It exits non-zero when the tools are missing or incomplete.

## Updating FFmpeg

1. Download the new release, compute its SHA-256 and verify the upstream PGP
   signature (`ffmpeg-devel.asc`, key `FCF986EA15E6E293A5644F10B4322F04D67658D8`).
2. Update `FFMPEG_VERSION`/`FFMPEG_SHA256` in `scripts/ffmpeg/build.sh` and the
   CI cache key/version variables.
3. Check whether the new release renamed components used in the configure list.
4. Push a branch and let CI build all targets; download the artifacts and run
   `watchdog doctor` from the CI host.
5. Update this page and [licenses.md](licenses.md) in the same PR.
