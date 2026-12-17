# Proposal

## Why

Every protection in `add-job-security` rests on one thing: a worker must know who is on the team. Invite-only membership, per-PC keys, expiring invites and "only members can ask" all come before any job can be signed or any file served. This is mini project 4: the smallest working version of a team, so the later signing and membership checks have something real to build on. It also exercises Iroh's custom protocols and a PC's own key, which the farm will need.

## What Changes

- Add a Rust command-line program `potframe-team` in `potframe-team/`.
- One PC creates a team. It can print an invite code. Another PC joins with the code. Every member can list the team and see who is online.
- Each PC gets its own key, kept on that PC and never sent anywhere.
- No jobs, no files, no signing and no removal of members yet; those come in later changes.

## Capabilities

### New Capabilities
- `team-membership`: Create a team, invite PCs with single-use expiring codes, keep a shared member list, and show who is online.

### Modified Capabilities

## Impact

- New code: `potframe-team/` (Cargo package), built on the Iroh setup from `potframe-send`.
- New dependencies: `iroh`, `tokio`, `serde`, `serde_json`, `data-encoding`, `getrandom`.
- Data is stored in a folder on each PC (key and team file), see the design.
- Like `potframe-send`, it uses Iroh's default public relay and discovery for now; the plan's own team relay comes later.
