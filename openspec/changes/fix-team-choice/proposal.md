# Proposal

## Why

In a two-PC test on Windows, a PC that had been removed from team `test` and had left team `test-01` ran `leave`. It was told to choose between `test` and `test-01`, and `leave --team test` then answered "this PC is not in team test". Nothing was broken: `leave`, `remove` and `run --invite` choose among every team folder on the PC, including teams the PC is no longer in, and the message for a team it is out of doesn't say that it left or was removed. The same PC's `run --invite --team test-02` also printed a note about each old team, though it was only asked about `test-02`.

## What Changes

- `leave`, `remove` and `run --invite` choose among the teams this PC is still in. With one such team, `--team` is optional even if the PC has old teams; the list shown when a choice is needed holds only those teams.
- A `--team` that names only a team the PC left or was removed from says so ("This PC left team test and is no longer in it. Ask a member for a new invite code ..."). The same goes for a PC that is out of every team.
- A name is still matched across every team before the start of an id, so an old team's name never picks a current team by its id. A name shared by a team the PC is in and one it is out of picks the one it is in.
- `run --invite --team X` mentions no other team. Plain `run` still notes every team the PC is out of.
- `members` and `teams` keep showing every team, with its mark.

## Capabilities

### Modified Capabilities
- `multi-team`: "Choosing the team".
