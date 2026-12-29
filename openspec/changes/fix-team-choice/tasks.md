# Tasks

## 1. Choosing the team
- [x] 1.1 `pick_my_team` for `leave`, `remove` and `run --invite` (with and without the agent): only teams this PC is in; a name or id that fits only a team it is out of, or a PC out of every team, gets the left/removed notice; `pick_team` stays for `members`. Verify: unit test with a left team, a removed team whose name is the start of a current team's id, an id start that fits an old and a current team, a team left and a team in under the same name, and a PC out of every team.
- [x] 1.2 `run --invite --team` prints no notes about other teams this PC is out of. Verify: integration test that runs `run --invite --team class` after leaving studio.
- [x] 1.3 README: `--team` for `leave`, `remove` and `run --invite` offers only the teams this PC is in. Verify: commands match.

## 2. Checks
- [ ] 2.1 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean on Linux and Windows CI. Verify: the PR's checks.
