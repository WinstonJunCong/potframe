# Design

## Context

Follows `add-potframe-send`. Each mini project is a separate Cargo package with no workspace, so the workflow builds inside `potframe-send/`. A Windows build locally failed on a missing MSVC linker, which prompted this change.

## Goals / Non-Goals

**Goals:** a teammate downloads one file and runs it; a release is one `git tag` away.

**Non-Goals:** macOS or ARM builds, code signing, installers, automatic version bumping, checksums files, publishing `potframe-hash` and `potframe-render`, running tests on every pull request (a separate CI change).

## Decisions

- **Trigger: tags `v*` and `workflow_dispatch`.** The manual trigger lets us try the build without creating a release, which matters because the workflow can only run on GitHub. Alternative: also run on pull requests, deferred to a real CI change.
- **Matrix of two runners: `windows-latest` and `ubuntu-22.04`.** Native builds avoid cross-compiling. Ubuntu 22.04, not `latest`: a binary links against the glibc of the machine that built it, so an older builder runs on more distros (glibc 2.35 and newer, which includes current Arch). Alternative: a musl static build, rejected for now because it adds a target and TLS/DNS edge cases.
- **Windows: `-C target-feature=+crt-static`.** Links the C runtime into the `.exe`, so the Visual C++ Redistributable is not needed. Costs a slightly larger file.
- **Build with `--release --locked`.** `--locked` fails if `Cargo.lock` is out of date, so the release uses exactly the tested dependency versions.
- **Test before publishing, in the same job as the build.** A failing test on either system stops the release (the publish job needs both build jobs).
- **Linux file is a `.tar.gz`** because uploads lose the executable bit; a tarball keeps it. The Windows file is the bare `.exe`.
- **Publish job uses the preinstalled `gh` CLI** (`gh release create --generate-notes`) with the built-in `GITHUB_TOKEN` and `permissions: contents: write` on that job only. Only GitHub's own `actions/checkout`, `upload-artifact` and `download-artifact` are used; no third-party actions.
- **Release version is the tag.** It is not checked against the version in `Cargo.toml`. `shortcut: tag and Cargo version may disagree, add a check when versions matter to users.`
- **Rust toolchain: the runners' preinstalled stable.** `shortcut: toolchain version floats with the runner image, pin it with rust-toolchain.toml if a build breaks after an image update.`

## Risks / Trade-offs

- [The workflow cannot be run before merge, so the first run may fail] → manual run on `main` first; fix forward in small PRs.
- [Tests that start two network processes might behave differently on GitHub runners, especially Windows] → they use local connections only; if flaky, fix the test rather than skipping it.
- [SmartScreen warns about the unsigned `.exe`] → documented in the release notes by the owner; signing is out of scope.
- [A pushed tag by anyone with write access publishes a release] → restrict who can push tags in the repository settings if the team grows.

## Open Questions

- Should `potframe-hash` and `potframe-render` ship too? Deferred until someone needs them as downloads.
