# Tasks

## 1. Lock and files
- [ ] 1.1 `agent.lock` taken with `File::try_lock`: by `run` for its whole life, by every other command while it works on the files. Never deleted or replaced. Order: owner check, `secure_dir`, lock, then anything else (`migrate_old_layout` included). Verify: integration tests for a second `run`, and that `agent.lock` is still there after the agent stops and after a crash.
- [ ] 1.2 The wait: every 200 ms try the lock, then the channel; one "waiting" line; after 60 s (shortened by `POTFRAME_WAIT_SECS` in tests) the "already running" or "folder busy" message with exit code 1. Verify: integration tests for a command while another program holds the lock, and for an agent that exits during the wait.
- [ ] 1.3 `agent.json` (address, token, pid, protocol number, version) written once the channel listens, deleted on stop; whoever takes the lock deletes a leftover `agent.json` and `agent.sock`. Verify: integration test that kills the agent, then runs `members` and `run` again.
- [ ] 1.4 Remove the polling in `reload_removals`; keep the re-read in `save_merged` and update its comment. Verify: existing removal tests still pass.
- [ ] 1.5 Data folder check in `run`, `create` and `join`: Windows network paths (`\\server\share`, `\\?\UNC\`, not `\\?\C:\`) or `DRIVE_REMOTE`; Linux mount type from `/proc/self/mountinfo` in the network list from the design; WSL `/mnt/<drive>` gets its own warning. Verify: unit tests on sample mountinfo lines (local, `nfs4`, `cifs`, `fuse.gvfsd-fuse`, WSL `9p`, a local mount nested under a network one) and on the Windows path forms.
- [ ] 1.6 20 s timeout on `join`'s request to the inviter, with and without an agent. Verify: test against an address that never answers.
- [ ] 1.7 Saves forced to disk before the rename (and the folder after it on Linux); rename retried for about a second on Windows; leftover `team.json.tmp` ignored. Verify: unit test that a team loads with a stale `team.json.tmp` beside it.
- [ ] 1.8 Linux: refuse when the data folder belongs to another user. Verify: unit test of the owner check; CI step running a command as root on a user's folder.
- [ ] 1.9 Windows default folder `%LOCALAPPDATA%\potframe` with the one-time move from `%APPDATA%\potframe` (rename, or copy then delete across drives). Verify: integration test on the Windows runner with an old folder in a fake `APPDATA`, run twice.

## 2. Local channel
- [ ] 2.1 tokio `net` feature. Linux: `agent.sock` in the data folder, peer user id check, clear error when the path is too long. Verify: unit test for the path-length check; CI step that connects as another user (`sudo -u nobody`) and is refused.
- [ ] 2.2 Windows: random pipe name, access list from the token user's SID only, remote clients refused, first instance; client with identification-only security. `windows-sys` as a direct Windows-only dependency. Verify: unit test for the access list text.
- [ ] 2.3 Token: random per start, in `agent.json`, sent first on every connection, checked by the client before it sends anything. Verify: integration test with a fake server on the address from a stale `agent.json` that receives nothing.
- [ ] 2.4 Messages: token line, request with `protocol`, `command`, `args`, `cwd`; `out`/`err` lines, `busy` every 10 s, one `exit`; unknown line kinds ignored; 64 KiB limit; hidden `ping`; protocol check with the which-side-is-older wording; the agent drops slow clients after 5 s; client gives up after 60 s with no line and reports an answer cut short. Verify: unit tests for the protocol check both ways and for malformed, oversized and cut-short messages.
- [ ] 2.5 Handles not passed to child processes. Verify: integration test that starts a long-running child from a test build of the agent, kills the agent, and starts `run` again.
- [ ] 2.6 No command port. Verify: Linux CI step that lists the agent's listening sockets (`ss -lpn`) and finds only Iroh's.

## 3. Requests in the agent
- [ ] 3.1 Command functions write to two writers (standard output, standard error) instead of `println!`/`eprintln!`; the agent sends each request's output; usage errors stay in the client; network handler lines stay in the agent's window. Verify: `teams` and `members` print the same with and without an agent.
- [ ] 3.2 One writer task in the agent for every team change, from commands and from the network (join handler, list swaps); a queued request whose client is gone is skipped; no team lock held across a network wait. Verify: integration test that a removal and a list swap at the same moment both end up saved.
- [ ] 3.3 `create` and `join` through the agent, served at once; the team map in `run` becomes changeable while it runs. Verify: integration test that joins a second team while `run` is active and sees the new member online without a restart.
- [ ] 3.4 `remove` through the agent wakes that team's links so the swap goes out now. Verify: integration test with three PCs and the regular swap gap stretched for the test: the third learns of the removal before that gap ends.
- [ ] 3.5 `leave` through the agent over its own links, "Told N of M", stop serving that team, stop the agent if no team is left. Verify: integration test as in `add-multi-team` 2.3, with the agent running.
- [ ] 3.6 `run --invite` while running asks the agent; one pending invite per team; joins matched by secret; used secrets remembered until expiry; new line above the code. Verify: integration tests for invites to two teams from one agent, "already used" on a second try, and a wrong secret using up nothing.
- [ ] 3.7 Clean stop on Ctrl-C, Ctrl-Break, SIGINT, SIGTERM, SIGHUP, under about 2 s; best effort on Windows window close, logoff and shutdown. Verify: integration test on Linux (SIGTERM) and on the Windows runner (Ctrl-Break to a child started in its own process group) that leaves no `agent.json` and shows the PC offline at once.

## 4. Without an agent
- [ ] 4.1 Every command keeps today's behaviour under the lock when no agent runs. Verify: the existing integration tests pass unchanged with no agent started.

## 5. Docs and checks
- [ ] 5.1 README: `run` is the agent, the commands ask it, the files in the data folder (`agent.lock` stays, the others only while `run` goes), the Windows folder now in `%LOCALAPPDATA%` (and how to copy it back for an older version), what happens without an agent, "stop run before updating", and not to put the data folder in OneDrive, Dropbox, Google Drive or a network drive (project files are fine anywhere). Verify: commands match the CLI.
- [ ] 5.2 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean; `openspec validate add-team-agent --strict` passes.
- [ ] 5.3 Manual, two PCs: README steps 1 to 12 with `run` left going on both while the other commands run. On Windows also: open the pipe from a second user account and see it refused; an elevated agent with a normal command and the other way round; a Windows PC upgrading from `%APPDATA%`. Record the result in the PR.
- [ ] 5.4 When archiving: archive `add-team-invites`, `add-team-removal`, `add-multi-team` and `add-job-security` first, then this change.
