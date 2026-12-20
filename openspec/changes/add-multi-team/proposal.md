# Proposal

## Why

An artist can belong to more than one group: a studio, a friend project, a class. Today a PC can be in one team only (`join` refuses when a team exists). The plan already expects several teams, so the files and commands should be shaped for it before more is built on the one-team layout.

## What Changes

- One folder per team on a PC, with the PC's key shared at the top. Existing single-team folders move over by themselves.
- `join` adds a team instead of refusing. New `teams` lists this PC's teams. New `leave` tells the other members and marks this PC out, keeping its key.
- `members`, `remove` and `run --invite` take `--team <name>`, optional when the PC is in one team.
- One `run` process serves all teams at once.
- A busy PC (rendering for one team) can be reported busy to the others; who goes first is left for phase 3.
- Commands with a missing word say what is missing instead of printing every usage line.

## Capabilities

### New Capabilities
- `multi-team`: a PC in several teams.

### Modified Capabilities
- `team-membership`: one team per PC no longer applies.

## Impact

- `potframe-team`: folder layout and a one-time move of old data, `main.rs` handlers look up the team by id, new commands.
- Needs the removal change (PR for `add-team-removal`) because `leave` reuses its notice.
- Spec only in this pull request; code follows separately.
