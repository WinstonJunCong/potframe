# Tasks

## 1. Links
- [x] 1.1 5 s limit on each list swap in `keep_link`, and on the last swap to a removed member. Verify: integration test with two PCs that disagree on membership.
- [x] 1.2 `swap_lists` tells a member answer from a removed-PC answer (an empty member list); online only after a member answer; one note per link when this PC still counts itself in. Verify: same test, which fails when a removed-PC answer counts as a member answer.
- [x] 1.3 15 s limit for the next request on incoming hello and join connections; 5 s to write an answer; after a refusal or a join answer, 5 s for receipt and 5 s to hang up, then close. Verify: integration test with silent strangers on both protocols, a refused stranger that never hangs up, and strangers with a zero receive window on both protocols.
- [x] 1.4 QUIC limits in `run`: 2 bidirectional streams, no unidirectional ones, 128 KiB per stream, 256 KiB per connection. Verify: the existing integration tests still pass.
- [x] 1.5 30 s between tries on a link whose other PC does not count this PC in. Verify: the disagreement test.

## 2. Team folders
- [x] 2.1 `list_teams` reads only folders (warns on links) and skips a damaged team file with a warning; a folder that cannot be made private still stops it; `folder_for` treats a damaged folder as taken. Verify: unit test with `.DS_Store`, `desktop.ini`, an empty folder and a damaged `team.json`, and `folder_for` next to it; integration test of `teams`.
- [x] 2.2 `short_id` counts characters, not bytes. Verify: unit test with 2-byte characters.

## 3. Join
- [x] 3.1 `check_joined`: right team id (hex), inviter in it, this PC in it, before saving. Verify: unit tests for each refusal, including a removal at the same second as the join.
- [x] 3.2 Invite code from standard input (CRLF and a byte-order mark trimmed); old form refused with a usage error; two words get their own message. Verify: integration tests for the old form with and without a name, two words, an empty code, and every existing join test now pastes the code.
- [x] 3.4 `add-team-agent`: its join scenario uses `join bob`, its out-of-scope note points here, and its design keeps reading the code before the lock. Verify: read through.
- [x] 3.3 README: new `join` usage and test steps. Verify: commands match the CLI.

## 4. Final checks
- [x] 4.1 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean on Linux; Windows through CI.
