# Proposal

## Why

Testing `potframe-team` on two PCs means installing Rust on both. GitHub can build the programs instead and hand over downloadable files. The single `release` workflow also made a poor name for something that builds on every branch, and a broken build should show on a pull request before merging.

## What Changes

- Split the workflow in two. `build.yml` builds and tests `potframe-send` and `potframe-team` for Windows and Linux and keeps the four files as artifacts. It runs on pull requests, pushes to `main`, and by hand on any branch, and can be called by other workflows.
- `release.yml` runs only on version tags, calls `build.yml`, then publishes the four files on the GitHub Release.

## Capabilities

### New Capabilities

### Modified Capabilities
- `release-binaries`: builds run on pull requests and by hand; more than one program is built; publishing stays tag-only.

## Impact

- Replaces `.github/workflows/release.yml` with `build.yml` plus a smaller `release.yml`.
- Free on a public repository; each pull request now runs four builds, a few minutes each.
- The workflow file is read from the branch that is started, so a branch needs this change to build `potframe-team`.
