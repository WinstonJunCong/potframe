# Tasks

## 1. Project and storage
- [x] 1.1 `potframe-team` package; data folder, key file (created once, owner-only on Unix), team file. Verify: tests that the key is stable across loads, has mode 0600 on Unix, and is never in any printed output.
- [x] 1.2 `create` and `members`. Verify: integration tests for a new team, creating twice, and listing without a network.

## 2. Invite and join
- [x] 2.1 Invite code encode, decode and validation (expiry, single use, wrong secret). Verify: unit tests with an injected clock for fresh, expired, used, wrong secret and garbled codes.
- [x] 2.2 `run --invite` and `join`. Verify: integration test of a full join between two processes; used code refused; identity claim must match the connection.

## 3. Presence and sharing
- [x] 3.1 `run`: answer members only, keep a connection to each member, report online while it is alive, offline when it drops (12 s idle), reconnect by itself. Verify: integration test where bob's `run` stops, is killed and restarts, and alice's output shows online, offline, online.
- [x] 3.2 List merging. Verify: unit tests (new member added, own address updated, another member's address kept); integration test where carol joins via bob and alice learns of carol.

## 4. Docs and final check
- [x] 4.1 `potframe-team/README.md` with the two-PC manual test. Verify: the commands match the CLI.
- [x] 4.2 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean.
- [x] 4.3 `openspec validate add-team-invites` passes.
- [x] 4.4 Manual: two different PCs, the test in the README. Passed: the owner ran it on two PCs, all good.
