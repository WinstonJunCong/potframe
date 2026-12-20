# Proposal

## Why

A release needs a `v<version>` tag, and today someone has to create and push it by hand after the merge. That step gets forgotten or done with the wrong number. The version in `Cargo.toml` is already written down in the pull request, so the tag can follow from it.

## What Changes

- New workflow `auto-tag.yml`. When a push to `main` has a version in the `potframe-*/Cargo.toml` files whose tag `v<version>` does not exist yet, it creates that tag and starts `release.yml` on it. No version bump means no tag.
- All four programs share one version. A bump in a pull request changes all four `Cargo.toml` files and their `Cargo.lock` entries together; the workflow refuses to tag if they disagree.
- `release.yml` can also be started by hand (`workflow_dispatch`) on a tag, which is how `auto-tag.yml` starts it.
- Version bump to 0.3.0 in this pull request, so merging it produces `v0.3.0` with the team removal change from #8 and the later work.

## Capabilities

### New Capabilities

### Modified Capabilities
- `release-binaries`: a version bump merged to `main` creates the tag and the release.

## Impact

- New `.github/workflows/auto-tag.yml`; `release.yml` gains a manual trigger.
- Needs `contents: write` (create the tag) and `actions: write` (start the release) in the auto-tag workflow only.
- The first merge after this one that raises the version is the first automatic release. Existing tags `v0.1.0` and `v0.2.0` were made by hand and are untouched.
