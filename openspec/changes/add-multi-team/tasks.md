# Tasks

## 1. Layout and moving
- [ ] 1.1 Team folders under `teams/`, folder naming with the id suffix on a clash, permissions on the whole tree. Verify: unit tests for naming, a clash and the file modes.
- [ ] 1.2 Move an old `team.json` into its team folder once. Verify: unit test that an old layout loads, moves, and a second start does nothing.

## 2. Commands
- [ ] 2.1 `join` adds a team; `create` can make more than one; `teams`. Verify: integration tests for a second team and for joining one you are already in.
- [ ] 2.2 `--team` choosing for `members`, `remove`, `run --invite`; errors that list teams. Verify: tests for one team (optional), several (needs it), and a name matching two teams.
- [ ] 2.3 `leave`. Verify: integration test where bob leaves one of two teams while connected to alice: alice sees him removed from that team only; bob keeps his key and can rejoin.
- [ ] 2.4 Clear errors for missing words. Verify: tests for join without a name and an unknown command.

## 3. Running
- [ ] 3.1 One `run` for all teams, team found by the id in the message, labelled online lines, skips left or removed teams. Verify: integration test with a PC in two teams and a member in each; leaving one team leaves the other online.

## 4. Docs and checks
- [ ] 4.1 README: layout, new commands, the two-PC test for two teams and for leave. Verify: commands match the CLI.
- [ ] 4.2 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean; `openspec validate add-multi-team` passes.
- [ ] 4.3 Manual, two PCs: both in two teams, leave one, rejoin. Record the result in the PR.
