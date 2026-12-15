# Proposal

## Why

Teammates and artists should be able to download a ready-made program and run it, without installing Rust or a C++ toolchain. Building on a Windows PC failed on the missing MSVC linker, and a Linux laptop would need its own toolchain too. Building on GitHub once per release removes that for everyone.

## What Changes

- Add a GitHub Actions workflow that, when a version tag is pushed, builds `potframe-send` for Windows and Linux, runs its tests, and publishes both programs on a GitHub Release.
- The workflow can also be started by hand to check the build without publishing.
- No change to any program's behaviour.

## Capabilities

### New Capabilities
- `release-binaries`: Build the PotFrame programs for Windows and Linux and publish them as downloads.

### Modified Capabilities

## Impact

- New file: `.github/workflows/release.yml`.
- Uses GitHub-hosted runners and the repository's built-in token; no extra secrets.
- Only `potframe-send` is built for now. The learning tools `potframe-hash` and `potframe-render` are not published. The real `potframe` program joins the list when it exists.
