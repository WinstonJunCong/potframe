# Proposal

## Why

Testing `potframe-team` on two PCs means installing Rust on both. GitHub can build the programs instead, on any branch, and hand over downloadable files.

## What Changes

- The release workflow builds `potframe-team` as well as `potframe-send`, for Windows and Linux.
- A manual start on any branch keeps all four files as run artifacts, without creating a release. (Manual starts already exist; this extends them to the new program.)
- Version tags publish both programs on the release, four files in total.

## Capabilities

### New Capabilities

### Modified Capabilities
- `release-binaries`: more than one program is built and published.

## Impact

- Changes `.github/workflows/release.yml` (a program dimension in the build matrix).
- The workflow file is read from the branch that is started, so a branch needs this change to be built by hand.
