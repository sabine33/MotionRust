# Security Policy

## Supported versions

Security fixes are applied to the latest released version of MotionRust.
The project is pre-1.0, so only the most recent minor release receives fixes.

| Version | Supported |
| :-- | :-- |
| latest release | ✅ |
| older releases | ❌ |

## Reporting a vulnerability

Please **do not** open a public issue for security problems.

Report vulnerabilities privately via either:

- [GitHub Security Advisories](https://github.com/sabine33/MotionRust-Engine/security/advisories/new)
  (preferred), or
- email **sabin.khanal.33@gmail.com** with a clear description, reproduction
  steps, and the affected version/commit.

You can expect an acknowledgement within 72 hours and an assessment within
7 days. Please allow time for a fix and coordinated disclosure before publishing
details.

## Scope

MotionRust is a local, offline renderer. The default build makes no network
requests and stores no credentials. Relevant areas include:

- parsing and validation of untrusted MotionScript YAML/JSON input
- path resolution for project assets and `includes:`
- FFmpeg command invocation for media sources
- the optional `preview` local HTTP server

Out of scope: vulnerabilities in third-party dependencies without a concrete
impact path, or issues requiring a malicious local user with the same
permissions as the renderer process.

## Dependencies

We use GitHub Dependabot and `cargo audit` in CI to monitor known
vulnerabilities in dependencies.
