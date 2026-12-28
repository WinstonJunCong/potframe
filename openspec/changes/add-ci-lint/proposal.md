# Proposal

## Why

CONTRIBUTING asks for clean `cargo fmt` and `cargo clippy`, but nothing checks it, so a PR that skips them still merges. CI also uses whatever Rust the runner image ships, so a new Rust release can change the compiler behind a release without anyone deciding to. The dependency tree (Iroh) is large and PotFrame is GPL-3.0, yet no check stops a dependency whose licence we can't ship, and nobody hears about published security advisories. We can't see which code has no tests. And the release-binaries spec promises that the release files run with nothing else installed, which no check proves.

## What Changes

- `rust-toolchain.toml` at the root pins one Rust version (1.100.1, with clippy and rustfmt) for every local build and every CI job, release builds included.
- New workflow `lint.yml`, separate from `build.yml` so `auto-tag` and `release` don't wait on it:
  - `fmt`: `cargo fmt --check` for all four programs (Linux).
  - `clippy`: `cargo clippy --locked --all-targets -- -D warnings` for all four, on Windows and Linux.
  - `deny`: `cargo deny check licenses bans sources` for all four with a root `deny.toml`: licences we can ship in a GPL-3.0 binary, no wildcard versions, crates.io only.
  - `advisories` (report only): `cargo deny check advisories` on pushes to `main`, by hand and every Monday, never on pull requests, so a new advisory doesn't turn unrelated PRs red.
  - `coverage` (report only): `cargo-llvm-cov` on Linux on pushes to `main` and by hand; a table in the run summary and the lcov files as an artifact. It never fails the run.
- `build.yml` checks what it packages: the Linux binary starts in a bare `ubuntu:22.04` container (pinned by digest, no network; usage, exit code 2) and the run summary shows the newest glibc it needs; the Windows `.exe` lists no Visual C++ runtime DLL.
- Each `Cargo.toml` states `license = "GPL-3.0-only"`. cargo-deny needs a licence for our own crates. `LICENSE` and the README say GPL-3.0 without saying "or later", so this picks "only"; switching to `GPL-3.0-or-later` is a one-word change if that is the intent.
- CONTRIBUTING says CI now enforces fmt, clippy and the licence check, and lists `ci` as a branch type. The README says the first build downloads the pinned Rust.
- This delivers the CI part of `add-team-agent` task 5.2 (fmt and clippy clean on Linux and Windows CI).

## Capabilities

### New Capabilities
- `ci-checks`: style, lint and dependency checks on every pull request; advisory and coverage reports.

### Modified Capabilities
- `release-binaries`: one pinned Rust version for releases; the packaged files are checked to start without extra installs.

## Impact

- New required checks for the `main` ruleset, added by the owner after merge: `fmt`, `clippy (windows-latest)`, `clippy (ubuntu-22.04)`, `deny`. `advisories` and `coverage` stay out of the ruleset. The `build (...)` and `test (...)` names don't change.
- Rust moves only when someone changes `rust-toolchain.toml`. Contributors' rustup installs that version on first use.
- Installing cargo-deny from source adds about 3 minutes to the `deny` job, alongside the build.
- The release build now pulls one pinned `ubuntu:22.04` image from Docker Hub (retried once). If Docker Hub is down, `main`'s build fails and the tag waits for the next passing build.
- GitHub pauses scheduled workflows in a public repo after 60 days with no activity; the weekly advisory run then has to be turned back on in the Actions tab.
- `add-team-agent` plans `rust-version = "1.89"`, but today's dependencies already need newer Rust (blake3's `constant_time_eq` 0.6.2 needs 1.95, `portmapper` and `netwatch` 1.91). Its `rust-version` has to be at least 1.95, or clippy's MSRV check and the resolver will fight the lock files.
- Not here: Dependabot, a minimum Rust version check (`rust-version` comes with `add-team-agent`), caching, and licence notices inside the release files. The notices are needed for compliance (MIT, BSD and Apache ask for them to ship with binaries), so they are a follow-up, not optional.
