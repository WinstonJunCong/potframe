# Proposal

## Why

Every team and transfer test runs on one machine, so nothing in CI shows that two PCs in different homes, on Windows and Linux, can form a team or move a file. That has been the manual two-PC test. Planning this test also turned up a real bug: `run --invite` builds the invite code right after the network socket opens, before Iroh has picked a relay, so the code usually holds only the inviting PC's local addresses. `join` sends its own address the same way, and `potframe-send` builds its ticket the same way. From another home, the other side then has to fall back on Iroh's address lookup, which is slow or fails.

## What Changes

- `run --invite`, `join` and `potframe-send send` wait up to 8 seconds for a relay before handing out their address (Iroh's first network check alone can take 5). Without internet no relay comes; after the wait they say so on stderr, and the address still works on the same network.
- New workflow `team-net.yml`: a Linux and a Windows GitHub runner, built with the release settings, form a team over the internet, with Iroh's public relay.
  - Linux creates the team and runs `run --invite`. Windows joins with the code on standard input and runs `run`. Both print `online:` for the other, and on both the member list is exactly the two of them, so a stranger who got in would fail the test.
  - Linux offers a 1 MiB random file with `potframe-send send`. Windows fetches it, and the hash from the transfer, Windows' `potframe-hash` and Linux's `potframe-hash` must all match.
  - Linux removes Windows. Windows' `run` reports the removal and ends; Linux prints a new `offline: win` and lists only itself.
- How the two jobs talk while both run: artifacts of this run, polled through the API. Windows makes an RSA key pair for this run and hands over the public half; Linux encrypts the invite code to it (a fresh AES key sealed with RSA-OAEP), so the code never travels or is logged in readable form. The code is masked in logs and kept in files only. No repo secret is needed, so pull requests from forks run it too. A job that fails hands over a marker, so the other stops waiting; failure logs leave out the code and keep only `team.json` from the data folders.
- A first job pings Iroh's four default relays. If none answers, the test is skipped with a warning naming them, so a red run points at PotFrame and not at Iroh's service.
- Runs on pull requests and pushes to `main` that touch the team, send or hash programs, the toolchain or the workflow, and by hand. Not part of `build.yml`, so it can never hold up a tag or a release.

## Capabilities

### New Capabilities
- `team-network-test`: a CI test of a team and a file transfer between two machines over the internet.

### Modified Capabilities
- `team-membership`: the invite code and the join request carry a relay address when one can be reached.
- `file-transfer`: the ticket carries a relay address when one can be reached.

## Impact

- Not a required check, and it stays that way while it depends on Iroh's public relay. If it is ever made required, the `paths` filter has to go first: a required check whose workflow was skipped by `paths` never reports and blocks the merge.
- About 15 to 20 minutes of wall time on the Windows runner (three release builds), alongside the other workflows. Free on a public repo.
- `run --invite`, `join` and `send` can take up to 8 seconds longer on a PC with no internet.
- Possible rare red run until the team agent lands: `remove` and `run` save the same team file without a lock, so a save at the same instant can lose the removal.
- What it does not cover: leaving and rejoining across machines (tested on one machine; comes back once `run` is the team agent and an invite no longer needs a restart), two PCs on the same network, direct (hole-punched) connections (the runners may or may not get one, and the test doesn't care), real Blender renders, the agent's local socket, macOS, signed binaries.
- When PotFrame gets its own relay (the plan's "no third-party servers"), hosted runners can't run it for each other: neither accepts incoming connections. Then either keep this test on Iroh's relay through a test-only setting, or move it to a relay both runners can reach. Decide that in the relay change.
- `add-team-agent` changes how `run --invite` gives out codes. Its tasks should include "team-net passes with `run` as the agent; add leave and rejoin across machines".
