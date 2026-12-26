# Contributing to MotionRust

Thanks for your interest in improving MotionRust! Bug reports, docs fixes,
examples, and code contributions are all welcome.

## Development setup

Requirements:

- Rust **1.90 or newer** (stable toolchain recommended)
- `nasm` on Linux x86_64 only when building with `--features av1` (AV1 assembly)
- `ffmpeg` and `ffprobe` on `PATH` only if you work with media/audio features
- Python 3 (for release tooling)

```bash
git clone https://github.com/sabine33/MotionRust.git
cd MotionRust
cargo build --release
./target/release/motionrust --help
```

`cargo build --release` includes the in-process H.264 MP4 encoder by default.
Use `cargo build --release --no-default-features` for a PNG-only build, or add
`--features av1` for AV1 encoding (`--codec av1`).

## Before opening a pull request

Run the same checks as CI:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features

# Validate every bundled example
cargo run --release -- check examples/graphics-typography/video.yaml
cargo run --release -- check examples/character-physics/video.yaml
cargo run --release -- check examples/talking-head/talking_head.yaml
cargo run --release -- check examples/full-schema/video.yaml
```

Keep changes focused, add or update tests where it makes sense, and update the
docs (`README.md`, `docs/`, example READMEs) when behaviour changes.

## Agent skill sync

`skills/motionrust-video/` is the source of truth for the standalone
[sabine33/motionrust-skill](https://github.com/sabine33/motionrust-skill) repo.

- Pushes that change `skills/motionrust-video/**` run
  `.github/workflows/sync-skill.yml`, which mirrors the folder to
  `motionrust-skill` when the `MOTIONRUST_SKILL_TOKEN` repository secret is set.
- The standalone repo also has a scheduled workflow that pulls
  `skills/motionrust-video/` from `main`, so it stays in sync even without the
  secret.
- To sync manually (commits locally by default; add `PUSH=1` to push):

```bash
./scripts/sync_skill.sh /path/to/motionrust-skill
PUSH=1 ./scripts/sync_skill.sh /path/to/motionrust-skill
```

## Commit messages and releases

MotionRust uses [Conventional Commits](https://www.conventionalcommits.org/)
to generate its changelog and choose the next version automatically:

- `feat: ...` → minor release
- `fix: ...`, `docs: ...`, `chore: ...`, `ci: ...`, `refactor: ...`,
  `perf: ...`, `test: ...` → patch release
- `feat!: ...` or a `BREAKING CHANGE:` footer → major release

Every push to `main` that passes CI automatically bumps the version in
`Cargo.toml`/`Cargo.lock`, updates `CHANGELOG.md`, tags `vX.Y.Z`, builds
release binaries for Linux, macOS and Windows, and publishes a GitHub Release.
Do **not** edit the version or `CHANGELOG.md` by hand inside feature PRs —
write a clear conventional commit message instead.

Add `[skip release]` to a commit message when a change should not trigger a
release (for example a docs-only tweak that does not need a new binary).

## Pull request checklist

- [ ] `cargo fmt --all --check` passes
- [ ] `cargo clippy --all-targets --all-features -- -D warnings` passes
- [ ] `cargo test --all-targets --all-features` passes
- [ ] New or changed behaviour is documented
- [ ] Commit messages follow Conventional Commits

By contributing, you agree that your contributions are licensed under the
[MIT License](LICENSE) and that you will follow the
[Code of Conduct](CODE_OF_CONDUCT.md).
