# Tasks

## 1. Pinned Rust
- [x] 1.1 `rust-toolchain.toml` at the root: 1.100.1, clippy and rustfmt, minimal profile. Verify: `cargo --version` in each program folder shows it.

## 2. lint.yml
- [x] 2.1 `fmt` and `clippy` jobs as in the proposal. Verify: `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings` clean for all four on Linux (local); Windows on this PR's run.
- [x] 2.2 `deny.toml` and the `deny` job; `license = "GPL-3.0-only"` in each `Cargo.toml`. Verify: `cargo deny check licenses bans sources` passes for all four (local).
- [x] 2.3 `advisories` and `coverage` jobs, never on pull requests, coverage with `continue-on-error`. Verify: `cargo deny check advisories` and `cargo llvm-cov --summary-only` run for all four (local); the jobs themselves after merge (or started by hand on this branch).

## 3. Release file checks
- [x] 3.1 `build.yml`: Linux binary in bare `ubuntu:22.04`, exit code 2, glibc in summary; Windows `dumpbin /dependents` with no VC runtime. Verify: this PR's build run.

## 4. Docs and checks
- [x] 4.1 CONTRIBUTING: what CI enforces and how to move the Rust version. Verify: read through.
- [ ] 4.2 `openspec validate add-ci-lint --strict` passes (CLI not installed where this was written).

## 5. Ruleset
- [ ] 5.1 Owner adds `fmt`, `clippy (windows-latest)`, `clippy (ubuntu-22.04)`, `deny` to the `main` ruleset after merge.
