# Tasks

## 1. Links
- [x] 1.1 5 s limit on each list swap in `keep_link`, and on the last swap to a removed member. Verify: integration test with two PCs that disagree on membership.
- [x] 1.2 `swap_lists` tells a member answer from a removed-PC answer (an empty member list); online only after a member answer; one note per link when this PC still counts itself in. Verify: same test, which fails when a removed-PC answer counts as a member answer.
- [x] 1.3 15 s limit for the next request on incoming hello and join connections; close 5 s after a refusal or a join answer. Verify: integration test with a silent stranger and a refused stranger that never hangs up.

## 2. Team folders
- [x] 2.1 `list_teams` reads only folders and skips a team it cannot load, with a warning. Verify: unit test with `.DS_Store`, `desktop.ini`, an empty folder and a damaged `team.json`; integration test of `teams`.
- [x] 2.2 `short_id` counts characters, not bytes. Verify: unit test with 2-byte characters.

## 3. Join
- [x] 3.1 `check_joined`: right team id (hex), inviter in it, this PC in it, before saving. Verify: unit tests for each refusal, including a removal at the same second as the join.
- [x] 3.2 Invite code from standard input; old form refused with a usage error. Verify: integration tests for the old form with and without a name, an empty code, and every existing join test now pastes the code.
- [x] 3.3 README: new `join` usage and test steps. Verify: commands match the CLI.

## 4. Final checks
- [x] 4.1 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean on Linux; Windows through CI.
