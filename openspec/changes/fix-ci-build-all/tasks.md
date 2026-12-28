# Tasks

## 1. Tests for every program
- [x] 1.1 `test` job in `build.yml`: `cargo test --locked` for `potframe-hash` and `potframe-render` on `windows-latest` and `ubuntu-22.04`. Verify: the job runs green on this branch (build started by hand) and in the pull request.

## 2. Pinned actions
- [x] 2.1 `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact` pinned to commit SHAs with version comments; `persist-credentials: false` on checkouts in `build.yml`. Verify: `grep uses: .github/workflows/*.yml` shows only SHAs.

## 3. Tag after the build
- [x] 3.1 `auto-tag.yml` on `workflow_run` of `build` for `main`: passed, push event, this repository; tag `head_sha`; one run at a time. Verify: after merge, the next version bump is tagged only once `build` on `main` is green (Actions tab).

## 4. Ruleset
- [ ] 4.1 Owner adds the four `test (...)` checks to the `main` ruleset after merge.
