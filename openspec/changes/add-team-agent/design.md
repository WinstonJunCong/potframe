# Design

## Context

Follows `add-multi-team` (one `run` for all teams, merged in #12) and keeps everything from `add-team-invites` and `add-team-removal`. The shape comes from the research Doc "Deadline vs PotFrame: what to copy": Deadline's Launcher is an always-on program on each PC that takes commands; PotFrame copies that, but commands come only from the same PC and the same user, never from the network.

Today `run`, `remove`, `leave` and `join` each open the team files, and `join` and `leave` each start their own Iroh endpoint. `run` polls the files every second to see what `remove` wrote (`reload_removals`), and `save_merged` carries a shortcut for the race that is left.

## Goals / Non-Goals

**Goals:** one program per data folder owns the key, the team files and the network links; the other commands ask it over a channel only this user can open; changes take effect at once; nothing breaks for someone who never leaves `run` going.

**Non-Goals:** starting at login or as a system service, a `stop` command and a log file (all belong to the start-at-login change; until then the agent always lives in a terminal where Ctrl-C works and its output is visible), rendering, owner controls, a tray icon, output for other programs, an online mark in `members` (phase 3's watchdog needs its own view of who is online), macOS testing (the Unix path should work there, it is not in CI), changing the network protocols or the team file format.

## Decisions

### The agent is `run`
`potframe-team run` becomes the agent. Same command, same online/offline/joined lines, same exit rules: it refuses to start with no active team and stops when the PC is out of all its teams. Alternative: a new `agent` command, rejected because the README test steps and people's habits already use `run`.

### One agent per data folder
The data folder (`POTFRAME_HOME`, else the usual place) is the unit, not the user. In normal use that is one per user per PC; the integration tests already use `POTFRAME_HOME` to play two PCs on one machine and keep doing so.

### Windows data folder moves to `%LOCALAPPDATA%`
- Today the Windows default is `%APPDATA%\potframe`. `%APPDATA%` is the *roaming* part of the profile: on school and office PCs with roaming profiles, Windows copies it to the server at logoff and onto every PC the user logs on to. That puts the same key on several PCs and lets team files overwrite each other, and no network-drive check sees it, because the folder is on the local disk while the user is logged on.
- New default: `%LOCALAPPDATA%\potframe`, which Windows never copies. `POTFRAME_HOME` still overrides it.
- **One-time move.** When the new folder has no `key` and `%APPDATA%\potframe` has one, the first command makes the new folder private, takes its lock, then moves `key`, `teams/` and an old `team.json` across (rename, or copy then delete when the two are on different drives because of folder redirection), and says once where the folder went. Running it twice does nothing. Linux is unchanged.
- No extra roaming-profile warning: once the folder is in `%LOCALAPPDATA%` it is not copied, and a `POTFRAME_HOME` on a network share is caught by the network-drive check below.
- `shortcut: the move is not undone by going back to an older version, which would look in %APPDATA% and find nothing; the README says to copy the folder back by hand.`

### The data folder stays on the PC's own disk
- Scope: only PotFrame's own data folder (`key`, `teams/`, the agent files). Scenes, textures and renders on a shared project drive are not affected; where they live is up to the studio.
- Why: the lock only means "one agent" when one PC owns the folder. On a network drive or in a sync app (OneDrive, Dropbox, Google Drive), two PCs can each take the lock on their own copy and both run an agent with the same key, and the sync app can overwrite one PC's team file with the other's.
- **Check: warn, do not refuse.** `run`, `create` and `join` (the commands that start the agent or make the key) check the data folder. If it is on a network drive, they print that the folder should be on this PC's own disk and why, then carry on. Refusing was the alternative, rejected because school and office PCs often keep the whole home folder on a network share: refusing would lock those people out with nothing they can change, while the real danger needs two PCs using the same folder at once.
- How, on Windows: a path that is a network path (`\\server\share`, or `\\?\UNC\...` after `canonicalize`) or whose drive `GetDriveTypeW` reports as `DRIVE_REMOTE` (the `windows-sys` dependency in "The local channel" below). A `\\?\C:\` path is a local drive, not a network path.
- How, on Linux: the file system type of the folder's mount from `/proc/self/mountinfo` (longest matching mount point) is one of `nfs`, `nfs4`, `cifs`, `smb3`, `smbfs`, `fuse.sshfs`, `fuse.gvfsd-fuse`, `fuse.rclone`, `fuse.s3fs`, `davfs`, `ceph`, `glusterfs`, `afs`, `lustre`. No new crate.
- **WSL.** A folder under WSL's `/mnt/<drive>` (type `9p` or `drvfs`) is on the Windows disk and may be shared with a Windows copy of PotFrame on the same PC, whose lock this one cannot see. The warning for that case says so instead of calling it a network drive.
- Sync apps keep folders on the local disk and cannot be detected reliably, so they get a README warning only: do not move the data folder into OneDrive, Dropbox, Google Drive or a network drive.
- `shortcut: only known network file system types are detected; extend the list if someone hits one that is missing.`

### The lock decides who writes
- `agent.lock` in the data folder. **It is never deleted or replaced**, by the agent or anyone else: if a lock file were deleted, a program that had already opened the old one and a program that made a new one could each hold "the" lock. It stays in the folder as an empty file once made. The agent holds an exclusive lock on it for as long as it lives, with `std::fs::File::try_lock` (in std since Rust 1.89; no new crate). The system drops the lock when the process ends, crash included. On Windows the release after a kill can take a moment; the wait below covers it.
- **Wrong owner.** On Linux, a command refuses to start, before it touches anything, when the data folder exists and belongs to another user (for example after `sudo -E potframe-team ...` would otherwise make root-owned files that lock the user out). Windows already makes the folder the user's own in `lock_down`.
- **Order for every command:** check the owner, make the data folder private (`secure_dir`), take or test the lock, and only then anything else. Moving an old `team.json` (`migrate_old_layout`, called by `list_teams`) and fixing permissions inside the tree change files, so they happen only while holding the lock, never on the way to asking an agent.
- Every other command tries to take the lock:
  - **Lock taken** → no agent is running. The command first deletes a leftover `agent.json` and `agent.sock` (proof of a dead agent, since nobody else holds the lock), then does its work on the files exactly as today and holds the lock until it is done. That includes `join` and `leave` starting their own endpoint, which is now safe because no agent can be online with the same key at that moment.
  - **Lock busy** → an agent or another command has it. The command reads `agent.json` and asks the agent.
- **The wait.** When the lock is busy and no agent answers, the command prints "waiting for another potframe-team program..." once and tries again every 200 ms, both ways each round: first the lock (if it is free now, the command does its work on the files), then the channel (if an agent answers, it asks the agent). So an agent that exits during the wait, for example after `leave` of its last team, lets the command go ahead on the files. After 60 seconds it stops with "another potframe-team program is using this folder" and exit code 1. It never works on the files while the lock is busy. Tests shorten the 60 seconds with `POTFRAME_WAIT_SECS`.
- `run` that finds the lock busy waits the same way. If an agent answers on the channel, it says an agent is already running and exits with an error.
- Without an agent, `join`'s request to the inviter gets a 20 second timeout (it has none today), so a command never holds the lock for longer than the others wait.
- This makes the agent, or the one command holding the lock, the only writer. The polling in `reload_removals` goes away.
- **Saves survive a crash or power cut.** `save_team` already writes a temporary file and renames it. It now also forces the temporary file to disk before the rename and, on Linux, the folder after it, so a crash or power cut leaves the old `team.json` or the new one, never an empty or half one. On Windows the rename is retried a few times over about a second when it is refused, because antivirus and the search indexer briefly hold new files open. A leftover `team.json.tmp` is ignored and replaced.
- `save_merged` keeps its re-read before saving. It costs nothing and still protects the one case the lock cannot: a `run` from 0.3 or earlier, which takes no lock, still going after an update. Only its shortcut comment changes to say so.
- `shortcut: an older run takes no lock; the README says to stop run before updating.`

### The local channel
tokio, which the program already uses, has both halves: `tokio::net::UnixListener` with peer credentials on Linux and `tokio::net::windows::named_pipe` on Windows. That needs only tokio's `net` feature. On Windows, building the pipe's access list and the drive check above need calls from `windows-sys`, already in the build through tokio and Iroh; it becomes a direct Windows-only dependency. Alternative: the `interprocess` crate, rejected because it is a new dependency and its Windows client does not ask for identification-only security (see below).

| | Linux (and macOS) | Windows |
|---|---|---|
| Address | `agent.sock` in the data folder | `\\.\pipe\potframe-<16 random hex>`, new each start |
| Agent side | The data folder is `0700` (`lock_down`), so other users cannot reach the socket. The agent also reads the client's user id from the socket and drops any client whose id differs from its own. | Access list built from the SID of the agent's own token user (not `USERNAME`, not "owner", which can be the Administrators group on an elevated token), granting that SID only and nothing to Everyone or anonymous. Remote clients refused. Created as the first instance, so a pipe that already exists under that name is an error. An elevated and a normal process of the same user share that SID, so either can be the agent and the other the command. |
| Client side | Checks the agent's token (below). | Opens the pipe with identification-only security (tokio's default), so a fake server cannot act as the user. Checks the agent's token (below). |
| Leftovers | A dead agent can leave `agent.sock` and `agent.json`. Whoever next takes the lock deletes them. | `agent.json` can be left; same rule. Pipes vanish with the process. |

- **The agent proves who it is.** Each start, the agent makes a random 16-byte token and writes it into `agent.json` in the private data folder. On every connection the agent sends the token first; the command compares it with `agent.json` and sends nothing if it differs. Only a process that can read the private folder knows the token. Why: Windows pipe names are one namespace for the whole machine and any user can list them, so a random name is only unguessable before it is first used. If `agent.json` were left behind by a crash and another user created a pipe with that name, a command would otherwise send its request, an invite code included, to them. A process id check was the alternative, rejected because Windows reuses process ids. The same check runs on Linux, so both systems share one code path.
- **Why a default pipe is not enough:** Windows' default access for a named pipe gives Everyone read access.
- `agent.json` holds the channel address, the token, the agent's process id, its protocol number and its program version. It is written once the channel listens and deleted when the agent stops. The token is a secret for this one start of the agent; the file sits in the private folder like the key.
- **Handles stay in the agent.** The lock file, the socket or pipe and the Iroh endpoint are not passed on to child processes (Rust's default on both systems; a task checks it), so a Blender started later by the agent cannot keep the lock alive after the agent dies or talk on its channel.
- **Never a network port.** No TCP or UDP listener for commands, not even on 127.0.0.1: any local user, and web pages in a browser, can reach a localhost port.
- **Socket path length.** Unix socket paths are limited to about 100 bytes. If `agent.sock` would be longer, `run` stops with a message that names the limit and suggests a shorter `POTFRAME_HOME`. `shortcut: no second socket location (like $XDG_RUNTIME_DIR); add one if real data folders hit the limit.`

### Messages
- One connection per request. The client sends one JSON line; the agent answers with JSON lines and closes. Lines are limited to 64 KiB, like the Iroh messages.
- First line from the agent: `{"token": "..."}` (see above).
- Request: `{"protocol": 1, "command": "remove", "args": ["bob", "--team", "studio"], "cwd": "/home/winst/scenes"}`. The command name is its own field so later requests that are not CLI commands fit; `cwd` is the folder the command was run in, carried now so phase 3 can send paths relative to it. The client checks the words first (wrong or missing words still print the usage line and exit with code 2 without asking anyone), then sends them. A hidden `ping` request answers with the agent's process id, protocol number and version; commands and tests use it to know the agent is ready. It is not a command users type.
- Answer: `{"out": "..."}` and `{"err": "..."}` lines, printed by the client to standard output and standard error as they arrive, then one `{"exit": <code>}`. While a request waits its turn or works, the agent sends `{"busy": true}` every 10 seconds. The agent runs the same function the command runs on its own and sends what it would have printed. Alternative: typed answers that the client formats, rejected for now because nothing outside the CLI needs data yet and it would mean two places that format the same output.
- **Phase 3 and the Blender add-on** will need data, long-running submits and progress. They get new answer kinds (data and progress lines) under a new protocol number; the token, `protocol`, `command`, `cwd`, `err` and `exit` stay as they are. A client ignores line kinds it does not know.
- **Output goes through writers.** Today the command functions call `println!` and `eprintln!`. They change to write to two writers passed in (standard output and standard error), so the agent can collect each request's output separately while other requests run. Capturing the whole process's output would mix requests. The network handlers' own lines (`joined:`, `learned:`, `online:`) still print in the agent's window.
- **Protocol number, not program version.** `PROTOCOL` is a number in the code, raised whenever the request or answer changes. The program version only changes once per phase, so it would miss changes in between. A request with a different number gets one `{"err": ...}` line and `{"exit": 1}`. The message depends on which side is newer, using the program version in `agent.json`: when the agent is older, "the running agent (0.3.x) is older than this command (0.4.0); press Ctrl-C where run is going, then start it again"; when the command is older, "this potframe-team (0.3.x) is older than the running agent (0.4.0); use the new program". The token line and the envelope (`protocol`, `err`, `exit`) never change, so any later version can read that refusal.
- **An answer cut short.** If the channel closes before `exit` (the agent stopped after `leave` of its last team, or was stopped mid-request), the client prints "the agent stopped before answering; check with potframe-team teams" and exits with code 1.
- **Timeouts.** The agent applies the network timeouts itself: 20 seconds for `join`, and `leave` keeps its 3 second connect and swap limits per member. The client gives up after 60 seconds with no line from the agent; each `busy` line starts the 60 seconds again, so time spent waiting its turn does not count against a request. The agent drops a client that has not sent its whole request within 5 seconds. A malformed request gets an error and nothing changes.
- The agent never holds a team's lock (`Mutex`) across a network wait.

### What each command does through the agent
- `create`: the agent makes the team folder and starts serving the team at once.
- `join`: the agent dials the inviter with its own endpoint (one identity on the network), saves the team, and starts serving it at once.
- `teams`, `members`: answered from the agent's memory, which matches the files.
- `remove`: the agent records the removal, saves, and wakes that team's links so the next list swap goes out now instead of within 5 seconds. The removed PC is told on any open link, as `add-team-removal` requires.
- `leave`: the agent records the leave, saves, swaps lists with every member over the links it has and tries the others once as `leave` does today, prints "Told N of M", and stops serving that team. If no active team is left, the agent stops after answering.
- `run --invite` while an agent runs: the agent makes a code for the chosen team, the command prints it and ends. The agent keeps one pending invite per team; a new one replaces the old. An incoming join is matched to the team whose pending secret it carries; the join message does not change. A used secret is remembered until it would have expired, so a second try still gets "already used", and a wrong secret uses up nothing. The line above the code says it works "while run keeps going on this PC" instead of "while this program keeps running".
- `run` while an agent runs: "an agent is already running for <folder>", exit code 1.
- **One writer inside the agent.** Every change to a team, whether from a command or from the network (a join through an invite, a list swap that merges members or removals), goes through one writer task in the agent, in the order it arrived; that task is the only code that saves team files. Reads can run alongside. A queued command request whose client has gone away is skipped, so a command that gave up never changes anything afterwards.

### Stopping
- On Ctrl-C and Ctrl-Break (Windows), and SIGINT, SIGTERM and SIGHUP (Linux): stop taking requests, close every Iroh link cleanly so teammates see the PC go offline at once, delete `agent.json` and `agent.sock`, release the lock. The stop work is kept under about 2 seconds.
- Closing the console window, logoff and shutdown on Windows: best effort. Windows gives a closing window about 5 seconds and may not tell a console program about logoff or shutdown at all, so the same stop is tried but not promised.
- What is promised in every case, crash included: the lock goes with the process, and the next program to take it deletes the leftovers. Teammates then see the PC go offline within the 12 second timeout.

### Upgrading from 0.3
- On Linux nothing moves. On Windows the data folder moves once from `%APPDATA%` to `%LOCALAPPDATA%` (above). Team files and key are otherwise untouched.
- New files: `agent.lock` stays once made; `agent.json` and `agent.sock` exist only while an agent runs.
- Someone who never leaves `run` going sees no difference: every command takes the lock and works on the files as before.
- Stop `run` before updating. On Windows the program file cannot even be replaced while `run` is going. An old `run` still going takes no lock and cannot be seen by the new program: a new `run` started next to it would put the same key on the network twice. Other new commands work on the files directly, which is today's behaviour; the old `run`'s polling picks them up and `save_merged`'s re-read keeps a removal from being lost. The README and the release notes say this.
- A later agent with a different protocol number refuses newer commands with the restart message.

### Archiving
The deltas for `multi-team` and `team-membership` modify requirements that live in `add-team-invites`, `add-team-removal` and `add-multi-team`, none archived yet. Those three are archived first, in that order, then this one.

## Risks / Trade-offs

- [The channel lets any program running as this user remove members or leave teams] → such a program can already read the key and edit the team files, which are protected by the same user boundary. The channel adds no new power and never returns the key.
- [A job's Blender process later runs as this user] → a `render-hardening` delta in this change says the sandbox blocks the data folder and the agent's channel, and Blender never inherits the agent's handles.
- [Windows access list built wrong leaves the pipe open to other users] → a unit test checks the access list text, and the two-PC test adds a check from a second Windows account.
- [Another local user squats a Windows pipe name] → random name per start, first instance on the agent side, token check and identification-only security on the client side, leftovers deleted by whoever takes the lock.
- [A hung agent makes every command wait] → commands give up after 60 seconds without a line from it; Ctrl-C on the agent always works, and its lock goes with it.
- [Timing checks are flaky in CI] → timing tests compare against a regular swap gap stretched for the test, not against wall-clock seconds on a busy runner.
- [Agent and fallback diverge] → both run the same functions; only who calls them changes. Integration tests run the main cases both ways.
- [Socket path too long on Linux] → clear error; shortcut above.
- [Data folder on a network drive or in a sync app, used by two PCs] → `run` warns for network drives; the README warns against both.

## Shortcuts

- `shortcut: an older run takes no lock, see above.`
- `shortcut: one socket location, see above.`
- `shortcut: an agent stops when the PC is out of all its teams, as run does today; keep it alive with no team when start-at-login lands.`

## Open Questions

- **Service mode and the limited worker account.** The channel rules and the data folder are tied to one user today. Start-at-login keeps that. A later system service, or the optional limited worker account in `render-hardening`, would run the agent as another account, which these rules would refuse. That change has to decide where the data folder lives then and which accounts the agent accepts (worded in this spec as "the data folder's owner, today the one user running the agent"). Not decided here.
