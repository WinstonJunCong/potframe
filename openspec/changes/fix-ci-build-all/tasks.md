# Tasks

## 1. Tests for every program
- [x] 1.1 `test` job in `build.yml`: `cargo test --locked` for `potframe-hash` and `potframe-render` on `windows-latest` and `ubuntu-22.04`. Verify: the job runs green on this branch (build started by hand) and in the pull request. `fail-fast: false`, so one red program does not cancel the others.
- [x] 1.2 potframe-render's `/bin/false` CLI test is Unix only (it failed on the Windows runner). Verify: the Windows render job is green.

## 2. Pinned actions
- [x] 2.1 `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact` pinned to commit SHAs with version comments; `persist-credentials: false` on checkouts in `build.yml`. Verify: `grep -n 'uses:' .github/workflows/*.yml | grep -v '\./'` shows only SHAs with version comments.

## 3. Tag after the build
- [x] 3.1 `auto-tag.yml` on `workflow_run` of `build` for `main`: passed, push or by-hand event, this repository; tag `head_sha`; one run at a time at job level; start the release for a tag that has none. Verify: after merge, the `build` run on `main` is followed by an `auto-tag` run that logs "v0.3.0 already exists, nothing to do", and this PR's own builds start no tag job. Later: the next version bump is tagged only once `build` on `main` is green.
- [x] 3.2 README: release steps say the tag waits for `main`'s build. Verify: read through.

## 4. Checks
- [ ] 4.0 `openspec validate fix-ci-build-all --strict` passes (CLI not installed where this was written).

## 5. Ruleset
- [ ] 5.1 Owner adds the four `test (...)` checks to the `main` ruleset after merge.
