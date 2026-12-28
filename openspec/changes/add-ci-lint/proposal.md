# Proposal

## Why

CONTRIBUTING asks for clean `cargo fmt` and `cargo clippy`, but nothing checks it, so a PR that skips them still merges. CI also uses whatever Rust the runner image ships, so a new Rust release can change the compiler behind a release without anyone deciding to. The dependency tree (Iroh) is large and PotFrame is GPL-3.0, yet no check stops a dependency whose licence we can't ship, and nobody hears about published security advisories. We can't see which code has no tests. And the README promises that the release files run without installing anything, which no check proves.

## What Changes

- `rust-toolchain.toml` at the root pins one Rust version (1.100.1, with clippy and rustfmt) for every local build and every CI job, release builds included.
- New workflow `lint.yml`, separate from `build.yml` so `auto-tag` and `release` don't wait on it:
  - `fmt`: `cargo fmt --check` for all four programs (Linux).
  - `clippy`: `cargo clippy --locked --all-targets -- -D warnings` for all four, on Windows and Linux.
  - `deny`: `cargo deny check licenses bans sources` for all four with a root `deny.toml`: licences we can ship in a GPL-3.0 binary, no wildcard versions, crates.io only.
  - `advisories` (report only): `cargo deny check advisories` on pushes to `main`, by hand and every Monday, never on pull requests, so a new advisory doesn't turn unrelated PRs red.
  - `coverage` (report only): `cargo-llvm-cov` on Linux on pushes to `main` and by hand; a table in the run summary and the lcov files as an artifact. It never fails the run.
- `build.yml` checks what it packages: the Linux binary starts in a bare `ubuntu:22.04` container (usage, exit code 2) and the run summary shows the newest glibc it needs; the Windows `.exe` lists no Visual C++ runtime DLL.
- Each `Cargo.toml` states `license = "GPL-3.0-only"`, matching `LICENSE` and the README (cargo-deny needs it for our own crates).
- CONTRIBUTING says CI now enforces fmt, clippy and the licence check.

## Capabilities

### New Capabilities
- `ci-checks`: style, lint and dependency checks on every pull request; advisory and coverage reports.

### Modified Capabilities
- `release-binaries`: one pinned Rust version for releases; the packaged files are checked to start without extra installs.

## Impact

- New required checks for the `main` ruleset, added by the owner after merge: `fmt`, `clippy (windows-latest)`, `clippy (ubuntu-22.04)`, `deny`. `advisories` and `coverage` stay out of the ruleset. The `build (...)` and `test (...)` names don't change.
- Rust moves only when someone changes `rust-toolchain.toml`. Contributors' rustup installs that version on first use.
- Installing cargo-deny from source adds about 3 minutes to the `deny` job, alongside the build.
- Not here: Dependabot, a minimum Rust version check (`rust-version` comes with `add-team-agent`), licence notices inside the release files, caching.
