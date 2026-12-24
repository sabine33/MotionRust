#!/usr/bin/env python3
"""Package a built MotionRust binary into a release archive with checksum.

Linux   -> motionrust-<platform>.tar.gz
Windows -> motionrust-<platform>.zip
macOS   -> motionrust-<platform>.dmg (disk image with install.sh + docs)

Used by .github/workflows/release.yml from each OS/arch matrix job.

Example:
  python3 scripts/package_release.py --version 0.1.0 \
      --asset-base motionrust-linux-x86_64 --target x86_64-unknown-linux-gnu \
      --binary target/release/motionrust --out-dir dist
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import stat
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXTRA_FILES = ["README.md", "LICENSE", "CHANGELOG.md"]

MACOS_INSTALL_SCRIPT = """#!/bin/sh
# Install the MotionRust CLI from this mounted DMG / folder.
set -eu
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ "$#" -ge 1 ]; then
  TARGET_DIR="$1"
elif [ -w /usr/local/bin ]; then
  TARGET_DIR="/usr/local/bin"
else
  TARGET_DIR="${HOME}/.local/bin"
fi
mkdir -p "$TARGET_DIR"
cp "$SCRIPT_DIR/motionrust" "$TARGET_DIR/motionrust"
chmod +x "$TARGET_DIR/motionrust"
xattr -d com.apple.quarantine "$TARGET_DIR/motionrust" 2>/dev/null || true
echo "Installed motionrust to $TARGET_DIR/motionrust"
case ":$PATH:" in
  *":$TARGET_DIR:"*) ;;
  *) echo "Add it to your PATH: export PATH=\\"$TARGET_DIR:\\$PATH\\"" ;;
esac
"""


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run(cmd: list[str]) -> None:
    result = subprocess.run(cmd, text=True, capture_output=True)
    if result.returncode != 0:
        raise SystemExit(
            f"command failed ({result.returncode}): {' '.join(cmd)}\n"
            f"{result.stdout}\n{result.stderr}"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument(
        "--asset-base",
        required=True,
        help="archive name without extension, e.g. motionrust-linux-x86_64",
    )
    parser.add_argument("--target", required=True, help="Rust target triple")
    parser.add_argument("--binary", required=True, help="path to built binary")
    parser.add_argument("--out-dir", default="dist")
    args = parser.parse_args()

    binary = Path(args.binary)
    if not binary.is_absolute():
        binary = ROOT / binary
    if not binary.exists():
        raise SystemExit(f"built binary not found: {binary}")

    out_dir = Path(args.out_dir)
    if not out_dir.is_absolute():
        out_dir = ROOT / out_dir
    out_dir.mkdir(parents=True, exist_ok=True)

    binary_name = binary.name  # motionrust or motionrust.exe
    is_windows = binary_name.lower().endswith(".exe")
    is_macos = "apple-darwin" in args.target

    stage = Path(tempfile.mkdtemp(prefix="motionrust-pkg-"))
    try:
        inner = stage / args.asset_base
        inner.mkdir()
        dest_bin = inner / binary_name
        shutil.copy2(binary, dest_bin)
        if not is_windows:
            dest_bin.chmod(
                dest_bin.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH
            )
        for name in EXTRA_FILES:
            src = ROOT / name
            if src.exists():
                shutil.copy2(src, inner / name)
        info = (
            f"MotionRust {args.version}\n"
            f"Target: {args.target}\n"
            f"Archive: {args.asset_base}\n"
            f"Built: {os.environ.get('GITHUB_SHA', 'local')}\n"
        )
        (inner / "BUILD_INFO.txt").write_text(info, encoding="utf-8")

        if is_macos:
            if shutil.which("hdiutil") is None:
                raise SystemExit(
                    "hdiutil is required to build the macOS DMG; run this on a macOS runner"
                )
            install_script = inner / "install.sh"
            install_script.write_text(MACOS_INSTALL_SCRIPT, encoding="utf-8")
            install_script.chmod(
                install_script.stat().st_mode
                | stat.S_IXUSR
                | stat.S_IXGRP
                | stat.S_IXOTH
            )
            archive = out_dir / f"{args.asset_base}.dmg"
            run(
                [
                    "hdiutil",
                    "create",
                    "-volname",
                    f"MotionRust {args.version}",
                    "-srcfolder",
                    str(inner),
                    "-ov",
                    "-format",
                    "UDZO",
                    "-fs",
                    "HFS+",
                    str(archive),
                ]
            )
        elif is_windows:
            archive = out_dir / f"{args.asset_base}.zip"
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zf:
                for path in sorted(inner.rglob("*")):
                    if path.is_file():
                        zf.write(path, Path(args.asset_base) / path.relative_to(inner))
        else:
            archive = out_dir / f"{args.asset_base}.tar.gz"
            with tarfile.open(archive, "w:gz") as tf:
                tf.add(inner, arcname=args.asset_base)

        digest = sha256_file(archive)
        checksum = out_dir / f"{archive.name}.sha256"
        checksum.write_text(f"{digest}  {archive.name}\n", encoding="utf-8")
        print(f"Packaged {archive} ({archive.stat().st_size} bytes)")
        print(f"SHA256 {digest}")
    finally:
        shutil.rmtree(stage, ignore_errors=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
