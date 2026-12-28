# Tasks

## 1. Lock and files
- [ ] 1.1 `agent.lock` taken with `File::try_lock`: by `run` for its whole life, by every other command while it works on the files. Order: `secure_dir`, lock, then anything else (`migrate_old_layout` included). Wait up to 60 s with one "waiting" line, then the "already running" or "folder busy" message. Verify: integration tests for a second `run`, and for a command while another program holds the lock.
- [ ] 1.2 `agent.json` (address, pid, protocol number) written once the channel listens, deleted on stop; whoever takes the lock deletes a leftover `agent.json` and `agent.sock`. Verify: integration test that kills the agent, then runs `members` and `run` again.
- [ ] 1.3 Remove the polling in `reload_removals`; keep the re-read in `save_merged` and update its comment. Verify: existing removal tests still pass.
- [ ] 1.4 20 s timeout on `join`'s request to the inviter, with and without an agent. Verify: unit or integration test against an address that never answers.

- [ ] 1.5 `run` warns at start when the data folder is on a network drive (Windows UNC path or `DRIVE_REMOTE`; Linux mount type from `/proc/self/mountinfo` in the known network list). Verify: unit tests for the Linux mount lookup on sample mountinfo lines (local, `nfs4`, `cifs`, a nested local mount under a network one) and for the Windows UNC path check.

## 2. Local channel
- [ ] 2.1 tokio `net` feature. Linux: `agent.sock` in the data folder, peer user id check, clear error when the path is too long. Verify: unit tests for the path-length check and the user id check; manual check from a second Linux user.
- [ ] 2.2 Windows: random pipe name, access list from the token user's SID only, remote clients refused, first instance; client with identification-only security and a server pid check against `agent.json`. `windows-sys` as a direct Windows-only dependency. Verify: unit test for the access list text; integration test that a pipe served by another process is refused.
- [ ] 2.3 Messages: one request line with `protocol` and `args`, `out`/`err` lines, one `exit`; 64 KiB limit; protocol check; the agent drops slow clients after 5 s; client waits up to 60 s and reports an answer cut short. Verify: unit tests for the protocol check and for malformed, oversized and cut-short messages.

## 3. Requests in the agent
- [ ] 3.1 The agent runs the same functions as the commands and sends their output; usage errors stay in the client. Verify: `teams` and `members` print the same with and without an agent.
- [ ] 3.2 `create` and `join` through the agent, served at once; the team map in `run` becomes changeable while it runs; no team lock held across a network wait. Verify: integration test that joins a second team while `run` is active and sees the new member online without a restart.
- [ ] 3.3 `remove` through the agent wakes that team's links so the swap goes out now. Verify: integration test with three PCs that the third learns of the removal in under 5 s.
- [ ] 3.4 `leave` through the agent over its own links, "Told N of M", stop serving that team, stop the agent if no team is left. Verify: integration test as in `add-multi-team` 2.3, with the agent running.
- [ ] 3.5 `run --invite` while running asks the agent; one pending invite per team; joins matched by secret; used secrets remembered until expiry; new line above the code. Verify: integration tests for invites to two teams from one agent, "already used" on a second try, and a wrong secret using up nothing.
- [ ] 3.6 Clean stop on Ctrl-C, Windows close/logoff/shutdown, Linux SIGTERM/SIGHUP. Verify: integration test that SIGTERM leaves no channel files and the other PC sees it offline at once.

## 4. Without an agent
- [ ] 4.1 Every command keeps today's behaviour under the lock when no agent runs. Verify: the existing integration tests pass unchanged with no agent started.

## 5. Docs and checks
- [ ] 5.1 README: `run` is the agent, the commands ask it, the new files in the data folder, what happens without it, "stop run before updating", and not to put the data folder in OneDrive, Dropbox, Google Drive or a network drive (project files are fine anywhere). Verify: commands match the CLI.
- [ ] 5.2 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean; `openspec validate add-team-agent --strict` passes.
- [ ] 5.3 Manual, two PCs: README steps 1 to 12 with `run` left going on both while the other commands run. On Windows, also open the pipe from a second user account and see it refused. Record the result in the PR.
- [ ] 5.4 When archiving: archive `add-team-invites`, `add-team-removal` and `add-multi-team` first, then this change.
