#!/usr/bin/env bash
# Sync the in-repo agent skill (skills/motionrust-video/) to the standalone
# motionrust-skill repository. The in-repo copy is the source of truth.
#
# Usage:
#   ./scripts/sync_skill.sh [DEST_DIR] [LABEL]
#
# Environment:
#   SKILL_REPO_URL  clone URL (default: https://github.com/sabine33/motionrust-skill.git)
#   PUSH=1          push the sync commit to origin/main
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:-$ROOT/../motionrust-skill}"
LABEL="${2:-}"
REPO_URL="${SKILL_REPO_URL:-https://github.com/sabine33/motionrust-skill.git}"

if [ ! -d "$DEST/.git" ]; then
  git clone "$REPO_URL" "$DEST"
fi

mkdir -p "$DEST/skills"
rm -rf "$DEST/skills/motionrust-video"
cp -a "$ROOT/skills/motionrust-video" "$DEST/skills/motionrust-video"

cd "$DEST"
git add skills/motionrust-video

if git diff --cached --quiet; then
  echo "motionrust-skill skill files are already up to date."
  exit 0
fi

git config user.name "${GIT_AUTHOR_NAME:-github-actions[bot]}"
git config user.email "${GIT_AUTHOR_EMAIL:-41898282+github-actions[bot]@users.noreply.github.com}"

if [ -n "$LABEL" ]; then
  MSG="chore(sync): update motionrust-video skill from MotionRust (${LABEL})"
else
  MSG="chore(sync): update motionrust-video skill from MotionRust"
fi

git commit -m "$MSG"

if [ "${PUSH:-0}" = "1" ]; then
  git push origin HEAD:main
else
  echo "Committed locally in $DEST. Re-run with PUSH=1 to push."
fi
