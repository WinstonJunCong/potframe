# Tasks

## 1. Relay before handing out an address
- [x] 1.1 `wait_online` (up to 5 s for `endpoint.online()`) before the invite code in `run --invite` and before the join request; the same wait before the ticket in `potframe-send send`. Verify: `cargo test` for both programs passes with no relay reachable (the wait times out and local addresses still work); fmt and clippy clean.

## 2. team-net workflow
- [x] 2.1 `relay` job pings the two default relays; `linux` and `windows` jobs skip when they don't answer.
- [x] 2.2 Handover through artifacts with the run attempt in their names: Windows' public key, Linux's encrypted invite plus ticket and hash, Windows' done signal. Code masked, only in files, never printed. Verify: the member-count helper tried against a list with a removed member (local).
- [x] 2.3 Steps: create, invite, join on stdin, both online, exactly two members on both, file transfer with three matching hashes, remove, Windows stops, Linux shows it offline and alone. Failure logs leave out line 1 of Linux's `run` output and the key files.
- [ ] 2.4 `team-net` green on this PR's run (both jobs; first run on real runners).

## 3. Docs and checks
- [x] 3.1 potframe-team and potframe-send READMEs say what the workflow covers and what is still tried by hand. Verify: read through.
- [ ] 3.2 `openspec validate add-team-e2e --strict` passes (CLI not installed where this was written).
