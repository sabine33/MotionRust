#!/bin/sh
# MotionRust one-line installer for Linux and macOS.
# Usage: curl -fsSL https://motionrust.pages.dev/install.sh | sh
set -eu

REPO="${MOTIONRUST_REPO:-sabine33/MotionRust}"
VERSION="${MOTIONRUST_VERSION:-}"
INSTALL_DIR="${MOTIONRUST_INSTALL_DIR:-}"
BIN_NAME="motionrust"

usage() {
  cat <<'EOF'
Install MotionRust from the latest GitHub Release.

Usage:
  curl -fsSL https://motionrust.pages.dev/install.sh | sh
  curl -fsSL https://motionrust.pages.dev/install.sh | sh -s -- [options]

Options:
  --version <tag>     Install a specific release tag (e.g. v0.1.2)
  --dir <path>        Install directory (default: /usr/local/bin if writable,
                      else ~/.local/bin)
  -h, --help          Show this help

Environment variables:
  MOTIONRUST_VERSION       Same as --version
  MOTIONRUST_INSTALL_DIR   Same as --dir
  MOTIONRUST_REPO          GitHub owner/repo (default: sabine33/MotionRust)
  MOTIONRUST_BASE_URL      Override release download base URL (mirrors/testing)

Supported platforms:
  Linux  x86_64 / aarch64  (.tar.gz)
  macOS  Intel / Apple Silicon  (.dmg)
Windows users: download the .zip from
  https://github.com/sabine33/MotionRust/releases/latest
EOF
}

fail() {
  echo "error: $*" >&2
  exit 1
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      [ "$#" -ge 2 ] || fail "--version requires a value"
      VERSION="$2"
      shift 2
      ;;
    --version=*)
      VERSION="${1#--version=}"
      shift
      ;;
    --dir|--install-dir)
      [ "$#" -ge 2 ] || fail "$1 requires a value"
      INSTALL_DIR="$2"
      shift 2
      ;;
    --dir=*|--install-dir=*)
      INSTALL_DIR="${1#*=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      fail "unknown option '$1' (try --help)"
      ;;
  esac
done

case "$(uname -s)" in
  Linux) OS="linux" ;;
  Darwin) OS="macos" ;;
  MINGW*|MSYS*|CYGWIN*|Windows_NT)
    echo "Windows detected — curl|sh is for Linux and macOS." >&2
    echo "Download the Windows .zip from https://github.com/${REPO}/releases/latest" >&2
    exit 1
    ;;
  *)
    fail "unsupported operating system: $(uname -s)"
    ;;
esac

case "$(uname -m)" in
  x86_64|amd64) ARCH="x86_64" ;;
  arm64|aarch64) ARCH="aarch64" ;;
  *)
    fail "unsupported architecture: $(uname -m)"
    ;;
esac

command -v curl >/dev/null 2>&1 || fail "curl is required"
if [ "$OS" = "macos" ]; then
  command -v hdiutil >/dev/null 2>&1 || fail "hdiutil is required to extract the macOS .dmg"
fi

TMPDIR_BASE="${TMPDIR:-/tmp}"
TMP_DIR="$(mktemp -d "${TMPDIR_BASE%/}/motionrust-install.XXXXXX")"
MOUNT_DIR=""
cleanup() {
  if [ -n "$MOUNT_DIR" ] && [ -d "$MOUNT_DIR" ]; then
    hdiutil detach "$MOUNT_DIR" -quiet >/dev/null 2>&1 || true
  fi
  rm -rf "$TMP_DIR"
}
trap cleanup 0 1 2 15

if [ -z "$VERSION" ]; then
  echo "→ Finding the latest MotionRust release..."
  TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    | head -n 1)"
  if [ -z "$TAG" ]; then
    RELEASE_URL="$(curl -fsSLI -o /dev/null -w '%{url_effective}' \
      "https://github.com/${REPO}/releases/latest" || true)"
    TAG="${RELEASE_URL##*/}"
  fi
  if [ -z "$TAG" ]; then
    fail "could not determine the latest release for ${REPO}"
  fi
else
  case "$VERSION" in
    v*) TAG="$VERSION" ;;
    *) TAG="v${VERSION}" ;;
  esac
fi

ASSET_BASE="${BIN_NAME}-${OS}-${ARCH}"
if [ "$OS" = "macos" ]; then
  ARCHIVE="${ASSET_BASE}.dmg"
else
  ARCHIVE="${ASSET_BASE}.tar.gz"
fi
BASE_URL="${MOTIONRUST_BASE_URL:-https://github.com/${REPO}/releases/download/${TAG}}"

echo "→ Installing MotionRust ${TAG} for ${OS}/${ARCH}"
echo "→ Downloading ${ARCHIVE}"
curl -fsSL --retry 3 --retry-delay 2 "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"

echo "→ Verifying SHA-256 checksum"
if curl -fsSL --retry 3 --retry-delay 2 \
  "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt"; then
  EXPECTED="$(awk -v f="$ARCHIVE" '$2 == f || $2 == "*" f { print $1; exit }' "${TMP_DIR}/SHA256SUMS.txt")"
  [ -n "$EXPECTED" ] || fail "checksum for ${ARCHIVE} not found in SHA256SUMS.txt"
  if command -v sha256sum >/dev/null 2>&1; then
    ACTUAL="$(sha256sum "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
  elif command -v shasum >/dev/null 2>&1; then
    ACTUAL="$(shasum -a 256 "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
  else
    ACTUAL=""
    echo "warning: neither sha256sum nor shasum found; skipping checksum verification" >&2
  fi
  if [ -n "$ACTUAL" ] && [ "$ACTUAL" != "$EXPECTED" ]; then
    fail "checksum mismatch for ${ARCHIVE} (expected ${EXPECTED}, got ${ACTUAL})"
  fi
else
  echo "warning: SHA256SUMS.txt unavailable; skipping checksum verification" >&2
fi

if [ "$OS" = "macos" ]; then
  MOUNT_DIR="${TMP_DIR}/mnt"
  mkdir -p "$MOUNT_DIR"
  echo "→ Mounting disk image"
  hdiutil attach -nobrowse -readonly -quiet -mountpoint "$MOUNT_DIR" "${TMP_DIR}/${ARCHIVE}" >/dev/null
  SOURCE_BIN="${MOUNT_DIR}/${BIN_NAME}"
else
  echo "→ Extracting archive"
  tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "$TMP_DIR"
  SOURCE_BIN="${TMP_DIR}/${ASSET_BASE}/${BIN_NAME}"
fi
[ -f "$SOURCE_BIN" ] || fail "binary not found inside ${ARCHIVE}"

if [ -z "$INSTALL_DIR" ]; then
  if [ "$(id -u)" -eq 0 ]; then
    INSTALL_DIR="/usr/local/bin"
  elif [ -w "/usr/local/bin" ]; then
    INSTALL_DIR="/usr/local/bin"
  else
    INSTALL_DIR="${HOME}/.local/bin"
  fi
fi

mkdir -p "$INSTALL_DIR" || fail "cannot create install directory ${INSTALL_DIR} (try --dir \$HOME/.local/bin)"
cp "$SOURCE_BIN" "${INSTALL_DIR}/${BIN_NAME}"
chmod +x "${INSTALL_DIR}/${BIN_NAME}"
if [ "$OS" = "macos" ]; then
  xattr -d com.apple.quarantine "${INSTALL_DIR}/${BIN_NAME}" 2>/dev/null || true
fi

INSTALLED_VERSION="$("${INSTALL_DIR}/${BIN_NAME}" --version 2>/dev/null | head -n 1 || true)"
echo "✓ Installed MotionRust to ${INSTALL_DIR}/${BIN_NAME}"
if [ -n "$INSTALLED_VERSION" ]; then
  echo "  ${INSTALLED_VERSION}"
fi
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*)
    ;;
  *)
    echo
    echo "Add MotionRust to your PATH:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac
echo
echo "Try it:"
echo "  motionrust --help"
echo "  motionrust docs"
