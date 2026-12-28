# Proposal

## Why

Three gaps in CI and releases found in the review of what is merged up to v0.3.0:

1. `potframe-hash` and `potframe-render` are never built or tested in CI. The build matrix covers only `potframe-send` and `potframe-team`, yet `auto-tag` treats all four as sharing one version, so a change can break hash or render and still be tagged and released.
2. GitHub Actions are pinned to moving tags (`actions/checkout@v4`). Whoever controls a tag can change what runs in our workflows, including the one that can push tags.
3. `auto-tag` runs on the push to `main` without waiting for `build`. A version bump on a commit whose build or tests fail still gets its tag; the release then fails, and the tag stays on a bad commit.

## What Changes

- `build.yml` gains a `test` job that runs `cargo test --locked` for `potframe-hash` and `potframe-render` on Windows and Linux. They are not packaged or released (they are not released today either). The release waits for it, as it waits for the rest of `build.yml`. On Windows, potframe-render's tests only cover argument handling for now: its process tests use a `/bin/sh` Blender stand-in, so one CLI test is now Unix only; a Windows stand-in comes with the real render work.
- Every action is pinned to a full commit SHA with the version in a comment. Checkouts in `build.yml` do not keep the token in the git config (`persist-credentials: false`).
- `auto-tag.yml` runs when `build` finishes on `main` (`workflow_run`), only if it passed and was started by a push or by hand on `main` in this repository, and tags the commit that was built (`head_sha`), even if `main` has moved on. Tag jobs run one at a time. If a tag exists without a release (the release failed to start), the next run starts it.

## Capabilities

### New Capabilities

### Modified Capabilities
- `release-binaries`: every program is tested in CI; a version tag is only created once `main`'s build has passed on that commit.

## Impact

- New required checks for the `main` ruleset: `test (windows-latest, potframe-hash)`, `test (windows-latest, potframe-render)`, `test (ubuntu-22.04, potframe-hash)`, `test (ubuntu-22.04, potframe-render)`. The four existing `build (...)` names do not change.
- Releases keep the same four files.
- A version bump is tagged a few minutes later than before (after `build` finishes on `main`).
- Updating a pinned action is a deliberate change of the SHA and the comment. The pins are the newest v4 of each action; moving to the current majors is a later chore.
- Not here: a `cargo fmt`/`clippy` job (one more required check; clippy wants a pinned toolchain, which comes with `add-team-agent`'s `rust-version`), and checking a hand-pushed tag against the Cargo versions.
