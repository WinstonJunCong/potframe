# Tasks

## 1. Private files
- [x] 1.1 Owner-only folder, key file and team file on Linux, re-applied on load. Verify: unit tests for modes `0700`/`0600` and for fixing a file made too open.
- [x] 1.2 Same on Windows with `icacls`, error if it fails. Verify: a test on the Windows build runner reads the access list back and finds only the current user.
- [x] 1.3 README: where the files are, what they are, never share, deleting leaves the team. Verify: paths match the code.

## 2. Removal
- [x] 2.1 Team file records removals and rejoins, old files still load; merge rule (newest time wins). Verify: unit tests for merge, old file, removal then rejoin.
- [x] 2.2 `remove <name>` and `members` output; `run` picks the file up within a second. Verify: tests for remove, remove yourself, unknown name.
- [x] 2.3 Refuse removed PCs on every protocol and close their connections; spread removals through list exchanges. Verify: integration tests with three processes: remove while connected, offline member learns later, removed PC cannot push a list.
- [x] 2.4 Rejoin with a fresh code. Verify: integration test; old code still single-use.

## 3. Telling the removed PC
- [x] 3.1 Remover does a last list swap before closing; members answer a removed PC with the removals. Verify: integration test where bob's `run` stops by itself after alice removes him, and `members` on bob says he is out.
- [x] 3.2 Offline case and stranger case. Verify: integration test where bob starts `run` after the removal and learns it from carol; unit test that removals from a non-member are not merged.
- [x] 3.3 `run` refuses to start while removed; rejoin works. Verify: integration test.

## 4. Final checks
- [x] 4.1 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean; `openspec validate add-team-removal` passes.
- [ ] 4.2 Manual, two PCs: remove one while both run, see it stop by itself, then rejoin with a fresh code. Record the result in the PR.
