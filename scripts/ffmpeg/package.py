#!/usr/bin/env python3
"""Package a built FFmpeg prefix into a deterministic, self-describing zip.

The archive layout consumed by `watchdog-media` is:

    manifest.json          version, target, source checksum, per-file hashes
    LICENSE.txt            LGPL-2.1 text
    README.txt             build provenance
    bin/ffmpeg[.exe]
    bin/ffprobe[.exe]

Fixed timestamps and sorted entries make repeated packaging of the same build
byte-stable, so the SHA-256 recorded by CI is meaningful.
"""

import argparse
import hashlib
import json
import os
import sys
import zipfile

FIXED_TIME = (1980, 1, 1, 0, 0, 0)
MANIFEST_NAME = "manifest.json"


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def add_bytes(archive, name, data, executable=False):
    info = zipfile.ZipInfo(name, date_time=FIXED_TIME)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3  # Unix, so the mode survives
    info.external_attr = (0o755 if executable else 0o644) << 16
    archive.writestr(info, data)


def add_file(archive, name, path, executable=False):
    info = zipfile.ZipInfo(name, date_time=FIXED_TIME)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3
    info.external_attr = (0o755 if executable else 0o644) << 16
    with open(path, "rb") as source, archive.open(info, "w") as target:
        while True:
            chunk = source.read(1024 * 1024)
            if not chunk:
                break
            target.write(chunk)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prefix", required=True, help="FFmpeg install prefix")
    parser.add_argument("--source", required=True, help="extracted FFmpeg source tree")
    parser.add_argument("--target", required=True, help="platform id, e.g. windows-x86_64")
    parser.add_argument("--version", required=True, help="FFmpeg version")
    parser.add_argument("--source-url", required=True)
    parser.add_argument("--source-sha256", required=True)
    parser.add_argument("--configure", required=True, help="configure command line")
    parser.add_argument("--output", required=True, help="zip path to create")
    args = parser.parse_args()

    binaries = []
    for name in ("ffmpeg", "ffmpeg.exe", "ffprobe", "ffprobe.exe"):
        path = os.path.join(args.prefix, "bin", name)
        if os.path.isfile(path):
            binaries.append(path)
    stems = {os.path.basename(path).removesuffix(".exe") for path in binaries}
    if stems != {"ffmpeg", "ffprobe"}:
        sys.exit(f"expected ffmpeg and ffprobe under {args.prefix}/bin, found {sorted(stems)}")

    license_path = os.path.join(args.source, "COPYING.LGPLv2.1")
    if not os.path.isfile(license_path):
        sys.exit(f"license text not found: {license_path}")
    with open(license_path, encoding="utf-8") as handle:
        license_text = handle.read()

    readme = (
        f"watchdog bundled FFmpeg {args.version} ({args.target})\n"
        "\n"
        "License: LGPL-2.1-or-later (see LICENSE.txt). Built with GPL and\n"
        "nonfree components disabled and without autodetected external\n"
        "libraries. The binaries statically link FFmpeg; the corresponding\n"
        "source is the pinned tarball below, and the complete build recipe is\n"
        "scripts/ffmpeg/build.sh in https://github.com/Mohamed-Kilany/watchdog.\n"
        "\n"
        f"Source: {args.source_url}\n"
        f"SHA-256: {args.source_sha256}\n"
        "\n"
        f"Build: {args.configure}\n"
    )

    payload = []
    for path in sorted(binaries):
        payload.append((f"bin/{os.path.basename(path)}", path, True))
    payload.append(("LICENSE.txt", license_path, False))
    payload.append(("README.txt", None, False))

    manifest = {
        "tool": "ffmpeg",
        "version": args.version,
        "target": args.target,
        "license": "LGPL-2.1-or-later",
        "linkage": "static",
        "source": args.source_url,
        "source_sha256": args.source_sha256,
        "build_recipe": "scripts/ffmpeg/build.sh",
        "configure": args.configure,
        "files": [
            {
                "path": name,
                "size": os.path.getsize(path) if path else len(readme.encode()),
                "sha256": sha256_file(path) if path else hashlib.sha256(readme.encode()).hexdigest(),
            }
            for name, path, _ in payload
        ],
    }

    os.makedirs(os.path.dirname(os.path.abspath(args.output)), exist_ok=True)
    with zipfile.ZipFile(args.output, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, path, executable in payload:
            if path is None:
                add_bytes(archive, name, readme.encode(), executable=False)
            else:
                add_file(archive, name, path, executable=executable)
        add_bytes(
            archive,
            MANIFEST_NAME,
            (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode(),
        )

    digest = sha256_file(args.output)
    sums = os.path.join(os.path.dirname(os.path.abspath(args.output)), "SHA256SUMS")
    with open(sums, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(f"{digest}  {os.path.basename(args.output)}\n")
    print(f"archive   {args.output}")
    print(f"sha256    {digest}")
    print(f"size      {os.path.getsize(args.output)}")


if __name__ == "__main__":
    main()
