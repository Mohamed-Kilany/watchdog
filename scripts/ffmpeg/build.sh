#!/usr/bin/env bash
# Build the LGPL FFmpeg/ffprobe pair that watchdog embeds.
#
# Usage:
#   FFMPEG_TARGET=linux-x86_64 bash scripts/ffmpeg/build.sh
#   FFMPEG_TARGET=windows-x86_64 bash scripts/ffmpeg/build.sh   # inside MSYS2 MINGW64
#   FFMPEG_TARGET=macos-arm64 bash scripts/ffmpeg/build.sh
#
# Requirements: bash, curl, tar with xz, make, a C compiler, nasm on x86_64,
# zlib headers and python3 (packaging). The full prerequisites per OS are in
# docs/ffmpeg-build.md.
#
# Output: target/ffmpeg-dist/<target>/ffmpeg-<target>.tar.gz and SHA256SUMS.
#
# License: LGPL-2.1-or-later. GPL/nonfree components are disabled and
# --disable-autodetect keeps distro codec libraries (libx264, libx265, ...)
# out of the build. The recipe and the pinned source tarball are the
# corresponding-source offer; see docs/licenses.md.
set -euo pipefail

FFMPEG_VERSION="${FFMPEG_VERSION:-8.1.4}"
FFMPEG_SHA256="${FFMPEG_SHA256:-8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac}"
TARGET="${FFMPEG_TARGET:?set FFMPEG_TARGET (linux-x86_64, windows-x86_64, macos-arm64, ...)}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BUILD_ROOT="${FFMPEG_BUILD_ROOT:-$ROOT/target/ffmpeg-build/$TARGET}"
DIST_DIR="${FFMPEG_DIST_DIR:-$ROOT/target/ffmpeg-dist/$TARGET}"
SRC_DIR="$BUILD_ROOT/src"
STAGE_DIR="$BUILD_ROOT/stage"
PREFIX="$STAGE_DIR/opt/ffmpeg"
TARBALL="$BUILD_ROOT/ffmpeg-$FFMPEG_VERSION.tar.xz"
ARCHIVE="$DIST_DIR/ffmpeg-$TARGET.tar.gz"

mkdir -p "$BUILD_ROOT" "$DIST_DIR"

job_count() {
    if command -v nproc >/dev/null 2>&1; then
        nproc
    else
        sysctl -n hw.ncpu
    fi
}

verify_download() {
    if [ ! -f "$TARBALL" ]; then
        echo "downloading FFmpeg $FFMPEG_VERSION"
        curl -fL --retry 3 --retry-delay 2 -o "$TARBALL.part" \
            "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz"
        mv "$TARBALL.part" "$TARBALL"
    fi
    if command -v sha256sum >/dev/null 2>&1; then
        printf '%s  %s\n' "$FFMPEG_SHA256" "$TARBALL" | sha256sum -c -
    else
        printf '%s  %s\n' "$FFMPEG_SHA256" "$TARBALL" | shasum -a 256 -c -
    fi
}

# The component list is deliberately small: containers and codecs an OTT test
# capture produces, the filters every M7 analyzer invokes, and image/audio
# writers for evidence. Network protocols, devices, encoders we do not use and
# all GPL libraries stay out.
configure_flags() {
    local arch
    arch="$(uname -m)"
    local flags=(
        "--prefix=/opt/ffmpeg"
        --disable-gpl
        --disable-nonfree
        --disable-doc
        --disable-debug
        --disable-autodetect
        --disable-network
        --disable-avdevice
        --disable-everything
        --enable-ffmpeg
        --enable-ffprobe
        --enable-static
        --disable-shared
        --enable-zlib
        --enable-protocol=file,pipe
        --enable-demuxer=aac,avi,concat,flac,flv,image2,matroska,mp3,mpeg,mpegts,mov,ogg,rawvideo,wav
        --enable-decoder=aac,ac3,alac,av1,dca,eac3,flac,h264,hevc,mjpeg,mp3,mpeg2video,mpeg4,opus,pcm_f32le,pcm_s16le,pcm_s24le,png,rawvideo,truehd,vorbis,vp8,vp9
        --enable-parser=aac,aac_latm,ac3,av1,dca,flac,h263,h264,hevc,mjpeg,mpegaudio,mpeg4video,mpegvideo,opus,png,vorbis,vp8,vp9
        --enable-bsf=aac_adtstoasc,extract_extradata,h264_mp4toannexb,hevc_mp4toannexb
        --enable-filter=amix,anull,anullsrc,aresample,asetpts,astats,atrim,blackdetect,blend,crop,ebur128,format,fps,freezedetect,metadata,overlay,pad,psnr,scale,scdet,select,setdar,setsar,setpts,showinfo,signalstats,silencedetect,split,ssim,tblend,thumbnail,tile,transpose,trim,volumedetect
        --enable-encoder=aac,mjpeg,mpeg4,pcm_s16le,png,rawvideo,wrapped_avframe
        --enable-muxer=flac,image2,matroska,mp4,mpegts,mov,null,ogg,rawvideo,segment,wav,webm
    )
    if [ "$arch" = "arm64" ] || [ "$arch" = "aarch64" ]; then
        flags+=(--disable-x86asm)
    fi
    if [ "${TARGET%%-*}" = "windows" ]; then
        # A single .exe per tool: no MinGW runtime DLLs to extract.
        flags+=(--extra-ldflags=-static)
    fi
    printf '%s\n' "${flags[@]}"
}

verify_download

if [ ! -f "$SRC_DIR/configure" ]; then
    mkdir -p "$SRC_DIR"
    tar -xJf "$TARBALL" -C "$SRC_DIR" --strip-components=1
fi

# macOS ships bash 3.2, which lacks `mapfile`; read the flags one per line.
FLAGS=()
while IFS= read -r flag; do
    FLAGS+=("$flag")
done < <(configure_flags)
if [ ! -f "$SRC_DIR/config.mak" ]; then
    echo "configuring FFmpeg $FFMPEG_VERSION for $TARGET"
    (cd "$SRC_DIR" && ./configure "${FLAGS[@]}")
fi

echo "building FFmpeg $FFMPEG_VERSION for $TARGET"
make -C "$SRC_DIR" -j"$(job_count)"
make -C "$SRC_DIR" install DESTDIR="$STAGE_DIR"

FFMPEG_BIN="$PREFIX/bin/ffmpeg"
FFPROBE_BIN="$PREFIX/bin/ffprobe"
if [ -f "$FFMPEG_BIN.exe" ]; then
    FFMPEG_BIN="$FFMPEG_BIN.exe"
    FFPROBE_BIN="$FFPROBE_BIN.exe"
fi

echo "verifying the built tools"
"$FFMPEG_BIN" -hide_banner -version | head -n 1
"$FFPROBE_BIN" -hide_banner -version | head -n 1

echo "checking required filters"
filters="$("$FFMPEG_BIN" -hide_banner -filters 2>&1)" || {
    status=$?
    echo "ffmpeg -filters failed with status $status" >&2
    echo "$filters" >&2
    exit 1
}
for filter in blackdetect freezedetect silencedetect ebur128 signalstats scdet psnr ssim; do
    if ! grep -Eq "[[:space:]]${filter}[[:space:]]" <<<"$filters"; then
        echo "missing required filter: $filter" >&2
        exit 1
    fi
done

echo "probing the clean fixture"
probe="$("$FFPROBE_BIN" -v error -select_streams v:0 \
    -show_entries stream=codec_name,width,height -of csv=p=0 \
    "$ROOT/tests/fixtures/video/clean-4s.mp4")" || {
    status=$?
    echo "ffprobe fixture check failed with status $status" >&2
    exit 1
}
if [ "$probe" != "h264,320,240" ]; then
    echo "ffprobe fixture check failed: expected h264,320,240 got '$probe'" >&2
    exit 1
fi

echo "running blackdetect on the black fixture"
black="$("$FFMPEG_BIN" -hide_banner -nostats -i "$ROOT/tests/fixtures/video/black-segment-4s.mp4" \
    -vf "blackdetect=d=0.1:pix_th=0.10" -an -f null - 2>&1)" || {
    status=$?
    echo "blackdetect fixture check failed with status $status" >&2
    echo "$black" >&2
    exit 1
}
if ! grep -q "black_start" <<<"$black"; then
    echo "blackdetect fixture check failed: no black_start reported" >&2
    echo "$black" >&2
    exit 1
fi

python_bin="${PYTHON:-}"
if [ -z "$python_bin" ]; then
    if command -v python3 >/dev/null 2>&1; then
        python_bin=python3
    else
        python_bin=python
    fi
fi

echo "packaging $ARCHIVE"
"$python_bin" "$ROOT/scripts/ffmpeg/package.py" \
    --prefix "$PREFIX" \
    --source "$SRC_DIR" \
    --target "$TARGET" \
    --version "$FFMPEG_VERSION" \
    --source-url "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" \
    --source-sha256 "$FFMPEG_SHA256" \
    --configure "(configure ${FLAGS[*]})" \
    --output "$ARCHIVE"
