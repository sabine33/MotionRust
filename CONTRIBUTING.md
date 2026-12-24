# Contributing to MotionRust

Thanks for your interest in improving MotionRust! Bug reports, docs fixes,
examples, and code contributions are all welcome.

## Development setup

Requirements:

- Rust **1.90 or newer** (stable toolchain recommended)
- `nasm` on Linux x86_64 (needed by `rav1e`'s AV1 assembly build)
- `ffmpeg` and `ffprobe` on `PATH` only if you work with media/audio features
- Python 3 (only for the benchmark harness and release tooling)

```bash
git clone https://github.com/sabine33/MotionRust-Engine.git
cd MotionRust-Engine
cargo build --release
./target/release/motionrust --help
```

`cargo build --release` includes the in-process MP4 encoder by default. Use
`cargo build --release --no-default-features` for a faster PNG-only build.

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

# Optional: MotionRust capability corpus (compile checks only)
./benchmark/run.sh --quick
```

Keep changes focused, add or update tests where it makes sense, and update the
docs (`README.md`, `docs/`, example READMEs) when behaviour changes.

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
