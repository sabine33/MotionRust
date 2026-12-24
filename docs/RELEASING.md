# Releasing MotionRust

Releases are automated. You do not edit versions or `CHANGELOG.md` by hand.

## Automatic flow

1. A pull request is merged / commit is pushed to `main`.
2. **CI** (`.github/workflows/ci.yml`) runs formatting, Clippy, tests and
   validates the bundled examples.
3. When CI succeeds on `main`, **Release** (`.github/workflows/release.yml`)
   runs via `workflow_run`:
   - `scripts/release.py --bump auto` inspects Conventional Commits since the
     last `v*` tag:
     | Commit | Version bump |
     | :-- | :-- |
     | `feat!:`, or `BREAKING CHANGE:` footer | major |
     | `feat:`, `feat(scope):` | minor |
     | `fix:`, `perf:`, `refactor:`, `docs:`, `test:`, `ci:`, `chore:`, `build:`, `style:` | patch |
   - The script updates the version in `Cargo.toml` and `Cargo.lock`, prepends
     a dated section to `CHANGELOG.md`, commits
     `chore(release): vX.Y.Z [skip ci]`, and pushes an annotated tag `vX.Y.Z`.
   - A build matrix compiles release binaries for:
     - Linux x86_64 (`motionrust-linux-x86_64.tar.gz`)
     - Linux arm64 (`motionrust-linux-aarch64.tar.gz`)
     - macOS Intel (`motionrust-macos-x86_64.dmg`)
     - macOS Apple Silicon (`motionrust-macos-aarch64.dmg`)
     - Windows x86_64 (`motionrust-windows-x86_64.zip`)
   - Linux ships as `.tar.gz`, Windows as `.zip`, and macOS as compressed `.dmg`
     disk images (built with `hdiutil` and containing `install.sh`).
   - Every archive includes the binary, `README.md`, `LICENSE` and
     `CHANGELOG.md`; SHA-256 files and a combined `SHA256SUMS.txt` are generated.
   - A GitHub Release is created with the generated changelog section as its
     notes and all archives attached.

The first run on a repository with no tags tags the current `Cargo.toml`
version (initially `v0.1.0`) and releases it.

## Skipping a release

Add `[skip release]` anywhere in a commit message (or use docs-only changes
that you don't want a new binary for) — `scripts/release.py` will skip creating
a version when every commit since the last tag is marked `[skip release]`.
The release commit itself uses `[skip ci]` and is ignored by CI/release so it
never creates a loop.

## Manual trigger / dry run

You can run the Release workflow manually from the Actions tab
(`workflow_dispatch`) and optionally force `bump` to `patch`, `minor`, `major`,
or `auto`. To preview locally:

```bash
python3 scripts/release.py --bump auto --dry-run
```

## Code signing and notarization

Optional signing steps run automatically when the corresponding secrets are
configured (macOS Developer ID + notarization, Windows Authenticode, Linux GPG).
See [`docs/SIGNING.md`](SIGNING.md) for certificates, secret names, costs, and
how to verify signed releases. Without secrets, release builds remain unsigned.

## Local test of the scripts

```bash
python3 -m py_compile scripts/release.py scripts/package_release.py
python3 scripts/release.py --bump auto --dry-run
```

## First-time repository setup

- Repository tags/releases and Actions must allow write access: the workflow
  declares `permissions: contents: write`.
- Enable GitHub Discussions for community Q&A.
- Branch protection on `main`: require CI to pass before merge. The auto-release
  workflow pushes the release commit/tag using the built-in `GITHUB_TOKEN`
  (`github-actions[bot]`), so allow that bot/app if branch protection is
  enabled, or keep "Allow specified actors to bypass" for GitHub Actions.
- Publish the repository under `MIT` (GitHub detects `LICENSE` automatically).
