# Tasks

## 1. Relay before handing out an address
- [x] 1.1 `wait_online` (up to 8 s for `endpoint.online()`, a note on stderr when it runs out) before the invite code in `run --invite` and before the join request; the same wait before the ticket in `potframe-send send`. Verify: `cargo test` for both programs passes with no relay reachable (the wait runs out and local addresses still work); fmt and clippy clean.

## 2. team-net workflow
- [x] 2.1 `relay` job pings the four default relays; `linux` and `windows` jobs skip when none answers.
- [x] 2.2 Handover through artifacts with the run attempt in their names: Windows' public key, Linux's encrypted invite plus ticket and hash, Windows' done signal. A failed job hands over a marker so its partner stops waiting. Code masked, only in files, never printed; GH_TOKEN only in the steps that fetch. Verify: the bash helpers tried under `bash -eo pipefail` (member list with a removed member, an old line not counted as new, timeouts).
- [x] 2.3 Steps: create, invite, join on stdin, both online, exactly two members on both, file transfer with three matching hashes, remove, Windows' `run` reports it and ends, Linux shows a new offline and lists itself alone. Failure logs (also on a cancel) leave out line 1 of Linux's `run` output and keep only `team.json` from the data folders.
- [ ] 2.4 `team-net` green on this PR's run (both jobs; first run on real runners).

## 3. Docs and checks
- [x] 3.1 potframe-team and potframe-send READMEs say what the workflow covers and what is still tried by hand; `add-team-agent` task 5.6 carries team-net over to the agent. Verify: read through.
- [ ] 3.2 `openspec validate add-team-e2e --strict` passes (CLI not installed where this was written).
