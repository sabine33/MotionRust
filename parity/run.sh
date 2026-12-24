#!/usr/bin/env bash
# HyperFrames parity harness runner for MotionRust.
#
#   ./parity/run.sh            build (debug) + check + snapshot every project
#   ./parity/run.sh --quick    build + compile checks only
#   ./parity/run.sh --release  build release binary first
#   MOTIONRUST_BIN=/path/to/motionrust ./parity/run.sh   use a prebuilt binary
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENGINE="$(cd "$HERE/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"

ARGS=()
BUILD_MODE="debug"
for arg in "$@"; do
  if [[ "$arg" == "--release" ]]; then
    BUILD_MODE="release"
  else
    ARGS+=("$arg")
  fi
done

if [[ -z "${MOTIONRUST_BIN:-}" ]]; then
  if [[ "$BUILD_MODE" == "release" ]]; then
    (cd "$ENGINE" && cargo build --release)
    export MOTIONRUST_BIN="$ENGINE/target/release/motionrust"
  else
    (cd "$ENGINE" && cargo build)
    export MOTIONRUST_BIN="$ENGINE/target/debug/motionrust"
  fi
fi

python3 "$HERE/harness.py" "${ARGS[@]}"
