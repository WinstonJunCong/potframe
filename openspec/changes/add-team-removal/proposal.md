# Proposal

## Why

Two gaps in `potframe-team` after the two-PC test passed:

1. The key file proves who a PC is. If another person or program on the same computer can read it, they can pretend to be that PC. Linux already creates it owner-only; the team file and the folder are not locked down, and Windows relies on defaults.
2. There is no way to take a PC out of a team: a lost laptop, someone who left, a key that leaked. Without it the team can only be rebuilt from scratch.

## What Changes

- Key file, team file and their folder are readable only by the user's own account, on Linux and Windows. The README says where they live, what they are, never to share them, and that deleting them leaves the team.
- Any member can remove a PC. The other members drop its connection and refuse it from then on, even though it still has its old key file. To come back it needs a fresh invite code.
- Invite codes stay single-use.
- Spec only in this pull request. Code follows in a separate pull request.

## Capabilities

### New Capabilities

### Modified Capabilities
- `team-membership`: file permissions, removing a member.

## Impact

- `potframe-team`: new `remove` command, the team file records removals, permission setup on both systems.
- The team file format gains a list of removed members, old files still load.
- Needs the team code from `add-team-invites` (merged).
