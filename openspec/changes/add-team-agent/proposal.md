# Proposal

## Why

Today every `potframe-team` command is its own program that reads and writes the team files, and `run` is one more program doing the same while it keeps the PC online. That causes three problems that get worse once jobs arrive in phase 3:

1. **Two writers.** `remove` writes the team file while `run` also saves it. `run` polls the file to pick up the removal, and `lib.rs` marks the gap as a shortcut: a save that lands at the wrong moment can be lost.
2. **Two copies of the same identity on the network.** `join` and `leave` start their own Iroh endpoint with the PC's key while `run` may already have one up with the same key. Iroh does not expect one identity in two places at once.
3. **Changes wait for a restart.** A team joined or created while `run` is going is not served until `run` is started again, and a removal only goes out on the next poll.

The research Doc "Deadline vs PotFrame: what to copy" recommends Deadline's Launcher shape without its network remote control: one always-on agent per PC that owns everything, and commands that only ask it.

## What Changes

- `potframe-team run` becomes the **agent**: the one program on the PC that holds the key, writes the team files and keeps the Iroh links. Same command, same output as today.
- While the agent runs, `create`, `join`, `teams`, `members`, `remove`, `leave` and `run --invite` send one request to it over a **local channel** (a Unix socket on Linux, a named pipe on Windows) and print its answer. They never open a network port and never touch the files themselves.
- Changes take effect at once: a joined or created team is served straight away, a removal is pushed to online members straight away, and `run --invite` gets a code from the running agent instead of needing a second `run`.
- With no agent running, every command works as it does today, under a lock so it can never write at the same time as an agent.
- A lock file proves an agent is alive, so there is never more than one per data folder.
- The agent shuts down cleanly on Ctrl-C, on closing the window, and on logoff or shutdown.
- PotFrame's own data folder must stay on the PC's own disk: `run` warns when it is on a network drive, and the README warns against sync apps. Project files on a shared drive are not affected.
- On Windows the data folder moves once from `%APPDATA%` (copied between PCs on roaming profiles) to `%LOCALAPPDATA%`.
- Team file saves are forced to disk, so a crash or power cut never leaves an empty file.
- No change to the network protocols (`potframe/join/0`, `potframe/hello/0`) or the team file format.

Out of scope: starting the agent at login or as a system service, a `stop` command and a log file (both come with start-at-login), deciding how a service or a limited worker account reaches the agent (an open question in the design), an online mark in `members`, a render loop, owner controls (allow rendering, stop after this frame), a tray icon, structured output for other programs, OpenJD.

## Capabilities

### New Capabilities
- `team-agent`: one agent per data folder that alone owns the key, the team files and the network links; commands talk to it over a local channel only this user can open; commands still work without it.

### Modified Capabilities
- `multi-team`: `run` also serves teams created or joined while it runs; `run --invite` works while the agent is already running.
- `team-membership`: a removal made while the agent runs goes out at once instead of on the next poll.
- `render-hardening`: Blender never inherits the agent's handles, and the sandbox blocks the data folder and the agent's channel.

## Impact

- `potframe-team`: new local channel and request handling in `run`, client paths in the other commands, a lock file. The polling in `reload_removals` goes away.
- No new crate on Linux: tokio's `net` feature has the socket and the named pipe. On Windows, `windows-sys` (already in the build through tokio and Iroh) becomes a direct dependency for the pipe's access list and its server process check.
- Users should stop `run` before updating to this version; the README says so.
- New files in the data folder: `agent.lock`, which stays once made, and `agent.json` and on Linux `agent.sock` while the agent runs.
- Windows users' data folder moves to `%LOCALAPPDATA%\potframe` by itself on first start.
- Spec only in this pull request; code follows in one separate pull request.
