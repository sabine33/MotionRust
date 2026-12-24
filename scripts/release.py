#!/usr/bin/env python3
"""Compute the next MotionRust version, update version files + CHANGELOG, and
emit GitHub Actions outputs / release notes.

Version policy (Conventional Commits since the previous v* tag):
  * feat!: / BREAKING CHANGE:  -> major
  * feat:                      -> minor
  * any other release commit   -> patch
  * commits containing [skip release] are ignored; if nothing releasable is
    found the release is skipped.

The first release (no tags yet) uses the version already in Cargo.toml.
"""

from __future__ import annotations

import argparse
import datetime as dt
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO_TOML = ROOT / "Cargo.toml"
CARGO_LOCK = ROOT / "Cargo.lock"
CHANGELOG = ROOT / "CHANGELOG.md"
DEFAULT_REPO = "sabine33/MotionRust-Engine"

TYPE_GROUPS = [
    ("Added", {"feat"}),
    ("Fixed", {"fix"}),
    ("Changed", {"perf", "refactor"}),
    ("Documentation", {"docs"}),
    ("Build", {"build", "deps"}),
    ("Maintenance", {"chore", "ci", "test", "style"}),
]

SUBJECT_RE = re.compile(
    r"^(?P<type>[A-Za-z]+)(?:\((?P<scope>[^)]+)\))?(?P<bang>!)?:\s*(?P<desc>.+)$"
)
SKIP_RELEASE_RE = re.compile(r"\[skip release\]", re.IGNORECASE)
SKIP_CI_RE = re.compile(r"\[skip ci\]", re.IGNORECASE)
RELEASE_SUBJECT_RE = re.compile(r"^chore(?:\(release\))?:\s*v?\d+\.\d+\.\d+", re.IGNORECASE)


def run(cmd: list[str], *, check: bool = True) -> str:
    result = subprocess.run(
        cmd, cwd=ROOT, text=True, capture_output=True, check=False
    )
    if check and result.returncode != 0:
        sys.stderr.write(
            f"command failed: {' '.join(cmd)}\n{result.stdout}\n{result.stderr}\n"
        )
        raise SystemExit(result.returncode)
    return result.stdout.strip()


def git_ok(cmd: list[str]) -> bool:
    return subprocess.run(cmd, cwd=ROOT, capture_output=True).returncode == 0


def latest_tag() -> str | None:
    out = run(
        ["git", "tag", "--list", "v[0-9]*", "--sort=-v:refname"], check=False
    )
    tags = [line.strip() for line in out.splitlines() if line.strip()]
    if not tags:
        return None
    # Prefer a tag reachable from HEAD.
    for tag in tags:
        if git_ok(["git", "merge-base", "--is-ancestor", tag, "HEAD"]):
            return tag
    return None


def read_cargo_version() -> str:
    text = CARGO_TOML.read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not m:
        raise SystemExit("could not find [package] version in Cargo.toml")
    return m.group(1)


def parse_version(v: str) -> tuple[int, int, int]:
    m = re.match(r"^v?(\d+)\.(\d+)\.(\d+)", v)
    if not m:
        raise SystemExit(f"unsupported version format: {v}")
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def bump_version(v: str, kind: str) -> str:
    major, minor, patch = parse_version(v)
    if kind == "major":
        return f"{major + 1}.0.0"
    if kind == "minor":
        return f"{major}.{minor + 1}.0"
    if kind == "patch":
        return f"{major}.{minor}.{patch + 1}"
    raise SystemExit(f"unknown bump kind: {kind}")


def collect_commits(range_spec: str | None) -> list[dict]:
    """Return commits in oldest -> newest order with parsed metadata."""
    args = ["git", "log", "--format=%H%x1f%an%x1f%B%x1e"]
    if range_spec:
        args.append(range_spec)
    else:
        args.append("HEAD")
    raw = run(args, check=True)
    commits = []
    for record in raw.split("\x1e"):
        record = record.strip("\n")
        if not record.strip():
            continue
        parts = record.split("\x1f")
        if len(parts) < 3:
            continue
        sha, author, body = parts[0].strip(), parts[1].strip(), parts[2]
        subject = body.splitlines()[0].strip() if body.splitlines() else ""
        commits.append({"sha": sha, "author": author, "body": body.strip(), "subject": subject})
    commits.reverse()
    return commits


def classify(commit: dict) -> dict | None:
    """Return parsed commit info, or None for commits ignored by release notes."""
    subject = commit["subject"]
    body = commit["body"]
    if not subject:
        return None
    if SKIP_RELEASE_RE.search(subject) or SKIP_RELEASE_RE.search(body):
        return None
    if RELEASE_SUBJECT_RE.match(subject):
        return None
    if subject.lower().startswith("merge "):
        # Keep merge commits as Maintenance notes unless the message has a
        # conventional-looking PR title, but exclude them from bump logic.
        return {
            "type": "merge",
            "scope": None,
            "desc": subject,
            "breaking": False,
            "is_conventional": False,
        }
    m = SUBJECT_RE.match(subject)
    if not m:
        return {
            "type": "other",
            "scope": None,
            "desc": subject,
            "breaking": "BREAKING CHANGE" in body,
            "is_conventional": False,
        }
    breaking = bool(m.group("bang")) or bool(
        re.search(r"^BREAKING[ -]CHANGE:", body, re.MULTILINE | re.IGNORECASE)
    )
    return {
        "type": m.group("type").lower(),
        "scope": m.group("scope"),
        "desc": m.group("desc").strip(),
        "breaking": breaking,
        "is_conventional": True,
    }


def choose_bump(classified: list[dict], requested: str) -> tuple[str | None, str | None]:
    """Return (kind, reason). kind is None when the release should be skipped."""
    relevant = [c for c in classified if c["type"] not in ("merge", "other")]
    if requested in ("patch", "minor", "major"):
        if not relevant and not classified:
            return None, "no commits to release"
        return requested, f"manual --bump {requested}"
    if requested == "none":
        return None, "bump disabled (--bump none)"
    # auto
    if any(c["breaking"] for c in classified):
        return "major", "breaking change detected"
    if any(c["type"] == "feat" for c in classified):
        return "minor", "new feature detected"
    if relevant:
        return "patch", "changes since last release"
    return None, "no releasable commits since last tag"


def group_commits(classified: list[dict]) -> list[tuple[str, list[str]]]:
    buckets: dict[str, list[str]] = {name: [] for name, _ in TYPE_GROUPS}
    buckets["Other"] = []
    for c in classified:
        desc = c["desc"]
        if c["scope"]:
            desc = f"**{c['scope']}:** {desc}"
        if c["breaking"]:
            desc = f"{desc} _(breaking)_"
        for group_name, types in TYPE_GROUPS:
            if c["type"] in types:
                buckets[group_name].append(desc)
                break
        else:
            if c["type"] in ("other", "merge"):
                buckets["Other"].append(desc)
            else:
                buckets["Maintenance"].append(desc)
    out = []
    for name in [n for n, _ in TYPE_GROUPS] + ["Other"]:
        if buckets[name]:
            out.append((name, buckets[name]))
    return out


def build_section(version: str, groups: list[tuple[str, list[str]]], repo: str,
                  prev_tag: str | None, date: str) -> str:
    lines = [f"## [{version}] - {date}", ""]
    for group_name, bullets in groups:
        lines.append(f"### {group_name}")
        lines.append("")
        for bullet in bullets:
            lines.append(f"- {bullet}")
        lines.append("")
    if prev_tag:
        lines.append(
            f"**Full Changelog**: https://github.com/{repo}/compare/{prev_tag}...v{version}"
        )
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def extract_changelog_section(version: str) -> str | None:
    if not CHANGELOG.exists():
        return None
    text = CHANGELOG.read_text(encoding="utf-8")
    pattern = re.compile(
        rf"^(## \[{re.escape(version)}\][^\n]*\n.*?)(?=^## \[|\Z)",
        re.MULTILINE | re.DOTALL,
    )
    m = pattern.search(text)
    if not m:
        return None
    return m.group(1).rstrip() + "\n"


def update_changelog(version: str, section: str, repo: str) -> None:
    text = CHANGELOG.read_text(encoding="utf-8") if CHANGELOG.exists() else (
        "# Changelog\n\nAll notable changes to MotionRust are documented in this file.\n\n"
        "## [Unreleased]\n"
    )
    if f"## [{version}]" in text:
        return
    # Insert after the Unreleased block (or at the end if missing).
    unreleased_match = re.search(r"^## \[Unreleased\][^\n]*\n", text, re.MULTILINE)
    if unreleased_match:
        after = text[unreleased_match.end():]
        next_heading = re.search(r"^## \[", after, re.MULTILINE)
        insert_at = unreleased_match.end() + (next_heading.start() if next_heading else len(after))
        before = text[:insert_at].rstrip() + "\n\n"
        after_text = text[insert_at:].lstrip("\n")
        text = before + section + ("\n" + after_text if after_text else "")
    else:
        text = text.rstrip() + "\n\n" + section
    # Refresh the [Unreleased] comparison link if links are used.
    compare_line = f"[Unreleased]: https://github.com/{repo}/compare/v{version}...HEAD"
    release_link = f"[{version}]: https://github.com/{repo}/releases/tag/v{version}"
    if re.search(r"^\[Unreleased\]:.*$", text, re.MULTILINE):
        text = re.sub(
            r"^\[Unreleased\]:.*$",
            lambda _m: f"{compare_line}\n{release_link}",
            text,
            count=1,
            flags=re.MULTILINE,
        )
    else:
        text = text.rstrip() + f"\n\n{compare_line}\n{release_link}\n"
    CHANGELOG.write_text(text.rstrip() + "\n", encoding="utf-8")


def update_cargo_version(version: str) -> None:
    text = CARGO_TOML.read_text(encoding="utf-8")
    new_text, count = re.subn(
        r'^(version\s*=\s*")[^"]+(")',
        rf"\g<1>{version}\g<2>",
        text,
        count=1,
        flags=re.MULTILINE,
    )
    if count != 1:
        raise SystemExit("failed to update version in Cargo.toml")
    CARGO_TOML.write_text(new_text, encoding="utf-8")

    if CARGO_LOCK.exists():
        lock = CARGO_LOCK.read_text(encoding="utf-8")
        pattern = re.compile(
            r'(name = "motionrust"\nversion = ")[^"]+(")'
        )
        new_lock, count = pattern.subn(rf"\g<1>{version}\g<2>", lock, count=1)
        if count == 1:
            CARGO_LOCK.write_text(new_lock, encoding="utf-8")


def write_github_output(path: str, values: dict[str, str]) -> None:
    with open(path, "a", encoding="utf-8") as fh:
        for key, value in values.items():
            value = str(value).replace("\n", " ")
            fh.write(f"{key}={value}\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--bump",
        choices=["auto", "patch", "minor", "major", "none"],
        default="auto",
        help="version bump strategy (default: auto from Conventional Commits)",
    )
    parser.add_argument("--dry-run", action="store_true", help="print decisions without writing files")
    parser.add_argument("--github-output", help="append outputs to this GitHub Actions output file")
    parser.add_argument("--notes-file", help="write generated release notes to this path")
    parser.add_argument(
        "--repo",
        default=os.environ.get("GITHUB_REPOSITORY", DEFAULT_REPO),
        help="GitHub owner/repo used in changelog links",
    )
    args = parser.parse_args()

    tag = latest_tag()
    current_version = read_cargo_version()
    date = dt.date.today().isoformat()

    if tag is None:
        # First release: use the version already in Cargo.toml.
        if git_ok(["git", "rev-parse", "-q", "--verify", "HEAD"]) is False:
            print("No commits found; nothing to release.")
            return 0
        target_version = current_version
        target_tag = f"v{target_version}"
        commits = collect_commits(None)
        classified = [c for c in (classify(x) for x in commits) if c]
        existing = extract_changelog_section(target_version)
        if existing:
            notes = existing
            changelog_changed = False
        else:
            notes = build_section(
                target_version, group_commits(classified), args.repo, None, date
            )
            changelog_changed = True
        cargo_changed = False
        print(
            f"Initial release: {target_tag} (version already {current_version})"
        )
        changed = changelog_changed or cargo_changed
        if args.dry_run:
            print(notes)
            return 0
        if changelog_changed:
            update_changelog(target_version, notes, args.repo)
        if args.notes_file:
            Path(args.notes_file).write_text(notes, encoding="utf-8")
        if args.github_output:
            write_github_output(
                args.github_output,
                {
                    "skip": "false",
                    "version": target_version,
                    "tag": target_tag,
                    "changed": str(changed).lower(),
                },
            )
        return 0

    # There is already a tag: ensure HEAD is not already tagged.
    head = run(["git", "rev-parse", "HEAD"])
    tag_sha = run(["git", "rev-list", "-n", "1", tag])
    if head == tag_sha and args.bump == "auto":
        print(f"HEAD is already tagged {tag}; skipping release.")
        if args.github_output:
            write_github_output(
                args.github_output,
                {"skip": "true", "version": "", "tag": "", "changed": "false"},
            )
        return 0

    commits = collect_commits(f"{tag}..HEAD")
    classified = [c for c in (classify(x) for x in commits) if c]
    kind, reason = choose_bump(classified, args.bump)
    if kind is None:
        print(f"Skipping release: {reason}")
        if args.github_output:
            write_github_output(
                args.github_output,
                {"skip": "true", "version": "", "tag": "", "changed": "false"},
            )
        return 0

    target_version = bump_version(current_version, kind)
    target_tag = f"v{target_version}"
    groups = group_commits(classified)
    if not groups:
        groups = [("Changed", [f"Release {target_version}"])]
    notes = build_section(target_version, groups, args.repo, tag, date)
    print(f"Release {target_tag}: {kind} bump ({reason}); {len(commits)} commit(s) since {tag}")
    print(notes)
    if args.dry_run:
        return 0

    update_cargo_version(target_version)
    update_changelog(target_version, notes, args.repo)
    if args.notes_file:
        Path(args.notes_file).write_text(notes, encoding="utf-8")
    if args.github_output:
        write_github_output(
            args.github_output,
            {
                "skip": "false",
                "version": target_version,
                "tag": target_tag,
                "changed": "true",
            },
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
