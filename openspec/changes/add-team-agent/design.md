# Design

## Context

Follows `add-multi-team` (one `run` for all teams, merged in #12) and keeps everything from `add-team-invites` and `add-team-removal`. The shape comes from the research Doc "Deadline vs PotFrame: what to copy": Deadline's Launcher is an always-on program on each PC that takes commands; PotFrame copies that, but commands come only from the same PC and the same user, never from the network.

Today `run`, `remove`, `leave` and `join` each open the team files, and `join` and `leave` each start their own Iroh endpoint. `run` polls the files every second to see what `remove` wrote (`reload_removals`), and `save_merged` carries a shortcut for the race that is left.

## Goals / Non-Goals

**Goals:** one program per data folder owns the key, the team files and the network links; the other commands ask it over a channel only this user can open; changes take effect at once; nothing breaks for someone who never leaves `run` going.

**Non-Goals:** starting at login or as a system service, a `stop` command (both belong to the start-at-login change; until then the agent always lives in a terminal where Ctrl-C works), rendering, owner controls, a tray icon, output for other programs, an online mark in `members` (phase 3's watchdog needs its own view of who is online), macOS testing (the Unix path should work there, it is not in CI), changing the network protocols or the team file format.

## Decisions

### The agent is `run`
`potframe-team run` becomes the agent. Same command, same online/offline/joined lines, same exit rules: it refuses to start with no active team and stops when the PC is out of all its teams. Alternative: a new `agent` command, rejected because the README test steps and people's habits already use `run`.

### One agent per data folder
The data folder (`POTFRAME_HOME`, else the usual place) is the unit, not the user. In normal use that is one per user per PC; the integration tests already use `POTFRAME_HOME` to play two PCs on one machine and keep doing so.

### The data folder stays on the PC's own disk
- Scope: only PotFrame's own data folder (`key`, `teams/`, the agent files). Scenes, textures and renders on a shared project drive are not affected; where they live is up to the studio.
- Why: the lock only means "one agent" when one PC owns the folder. On a network drive or in a sync app (OneDrive, Dropbox, Google Drive), two PCs can each take the lock on their own copy and both run an agent with the same key, and the sync app can overwrite one PC's team file with the other's.
- **Check: `run` warns, it does not refuse.** At start, if the data folder is on a network drive, `run` prints that the folder should be on this PC's own disk and why, then carries on. Refusing was the alternative, rejected because school and office PCs often keep the whole home folder on a network share: refusing would lock those people out with nothing they can change, while the real danger needs two PCs using the same folder at once.
- How: on Windows, a `\\server\share` path or `GetDriveTypeW` saying `DRIVE_REMOTE` (the `windows-sys` dependency in "The local channel" below). On Linux, the file system type of the folder's mount from `/proc/self/mountinfo` (longest matching mount point) is one of `nfs`, `nfs4`, `cifs`, `smb3`, `smbfs`, `fuse.sshfs`, `9p`. No new crate.
- Sync apps keep folders on the local disk and cannot be detected reliably, so they get a README warning only: do not move the data folder into OneDrive, Dropbox, Google Drive or a network drive.
- `shortcut: only known network file system types are detected; extend the list if someone hits one that is missing.`

### The lock decides who writes
- `agent.lock` in the data folder. The agent holds an exclusive lock on it for as long as it lives, with `std::fs::File::try_lock` (in std since Rust 1.89; no new crate). The system drops the lock when the process ends, crash included. On Windows the release after a kill can take a moment; the wait below covers it.
- **Order for every command:** make the data folder private (`secure_dir`), take or test the lock, and only then anything else. Moving an old `team.json` (`migrate_old_layout`, called by `list_teams`) and fixing permissions inside the tree change files, so they happen only while holding the lock, never on the way to asking an agent.
- Every other command tries to take the lock:
  - **Lock taken** → no agent is running. The command first deletes a leftover `agent.json` and `agent.sock` (proof of a dead agent, since nobody else holds the lock), then does its work on the files exactly as today and holds the lock until it is done. That includes `join` and `leave` starting their own endpoint, which is now safe because no agent can be online with the same key at that moment.
  - **Lock busy** → an agent or another command has it. The command reads `agent.json` and asks the agent. If there is no `agent.json` or the agent does not answer, it prints "waiting for another potframe-team program..." once and keeps trying for up to 60 seconds (another command may be finishing a `leave` or `join` over the network), then stops with "another potframe-team program is using this folder". It never works on the files while the lock is busy.
- `run` that finds the lock busy waits the same way. If an agent answers on the channel, it says an agent is already running and exits with an error.
- Without an agent, `join`'s request to the inviter gets a 20 second timeout (it has none today), so a command never holds the lock for longer than the others wait.
- This makes the agent, or the one command holding the lock, the only writer. The polling in `reload_removals` goes away.
- `save_merged` keeps its re-read before saving. It costs nothing and still protects the one case the lock cannot: a `run` from 0.3 or earlier, which takes no lock, still going after an update. Only its shortcut comment changes to say so.
- `shortcut: an older run takes no lock; the README says to stop run before updating.`

### The local channel
tokio, which the program already uses, has both halves: `tokio::net::UnixListener` with peer credentials on Linux and `tokio::net::windows::named_pipe` on Windows. That needs only tokio's `net` feature. On Windows, building the pipe's access list and asking a pipe for its server's process id need two calls from `windows-sys`, already in the build through tokio and Iroh; it becomes a direct Windows-only dependency. Alternative: the `interprocess` crate, rejected because it is a new dependency and its Windows client does not ask for identification-only security (see below).

| | Linux (and macOS) | Windows |
|---|---|---|
| Address | `agent.sock` in the data folder | `\\.\pipe\potframe-<16 random hex>`, new each start |
| Agent side | The data folder is `0700` (`lock_down`), so other users cannot reach the socket. The agent also reads the client's user id from the socket and drops any client whose id differs from its own. | Access list built from the SID of the agent's own token user (not `USERNAME`, not "owner", which can be the Administrators group on an elevated token), granting that SID only and nothing to Everyone or anonymous. Remote clients refused. Created as the first instance, so a pipe that already exists under that name is an error. |
| Client side | The socket sits in the private folder; nobody else can put one there. | Opens the pipe with identification-only security (tokio's default), so a fake server cannot act as the user. Checks that the pipe's server process id equals the `pid` in `agent.json` and refuses otherwise. |
| Leftovers | A dead agent can leave `agent.sock` and `agent.json`. Whoever next takes the lock deletes them. | `agent.json` can be left; same rule. Pipes vanish with the process. |

- **Why the client checks the pid on Windows:** pipe names are one namespace for the whole machine and any user can list them, so a random name is only unguessable before it is first used. If `agent.json` were left behind by a crash and another user created a pipe with that name, a command would otherwise send its request, an invite code included, to them. A pipe whose server is not the process named in `agent.json` is refused.
- **Why a default pipe is not enough:** Windows' default access for a named pipe gives Everyone read access.
- `agent.json` holds the channel address, the agent's process id and its protocol number. It is written once the channel listens and deleted when the agent stops. No secret is in it.
- **Never a network port.** No TCP or UDP listener for commands, not even on 127.0.0.1: any local user, and web pages in a browser, can reach a localhost port.
- **Socket path length.** Unix socket paths are limited to about 100 bytes. If `agent.sock` would be longer, `run` stops with a message that names the limit and suggests a shorter `POTFRAME_HOME`. `shortcut: no second socket location (like $XDG_RUNTIME_DIR); add one if real data folders hit the limit.`

### Messages
- One connection per request. The client sends one JSON line; the agent answers with JSON lines and closes. Lines are limited to 64 KiB, like the Iroh messages.
- Request: `{"protocol": 1, "args": ["remove", "bob", "--team", "studio"]}`, the command's own words. The client checks the words first (wrong or missing words still print the usage line and exit with code 2 without asking anyone), then sends them.
- Answer: `{"out": "..."}` and `{"err": "..."}` lines, printed by the client to standard output and standard error as they arrive, then one `{"exit": <code>}`. The agent runs the same function the command runs on its own and sends what it would have printed. Alternative: typed answers that the client formats, rejected because nothing outside the CLI needs data yet and it would mean two places that format the same output.
- **Protocol number, not program version.** `PROTOCOL` is a number in the code, raised whenever the request or answer changes. The program version only changes once per phase, so it would miss changes in between. A request with a different number gets one `{"err": ...}` line and `{"exit": 1}`: "the running agent speaks protocol X and this command speaks Y; press Ctrl-C where run is going, then start it again". The envelope (`protocol`, `err`, `exit`) never changes, so any later version can read that refusal.
- **An answer cut short.** If the channel closes before `exit` (the agent stopped after `leave` of its last team, or was stopped mid-request), the client prints "the agent stopped before answering; check with potframe-team teams" and exits with code 1.
- **Timeouts.** The agent applies the network timeouts itself: 20 seconds for `join`, and `leave` keeps its 3 second connect and swap limits per member. The client waits up to 60 seconds for an answer, always longer than the agent, so it never reports a failure for work the agent then finishes. The agent drops a client that has not sent its whole request within 5 seconds. A malformed request gets an error and nothing changes.
- The agent never holds a team's lock (`Mutex`) across a network wait.

### What each command does through the agent
- `create`: the agent makes the team folder and starts serving the team at once.
- `join`: the agent dials the inviter with its own endpoint (one identity on the network), saves the team, and starts serving it at once.
- `teams`, `members`: answered from the agent's memory, which matches the files.
- `remove`: the agent records the removal, saves, and wakes that team's links so the next list swap goes out now instead of within 5 seconds. The removed PC is told on any open link, as `add-team-removal` requires.
- `leave`: the agent records the leave, saves, swaps lists with every member over the links it has and tries the others once as `leave` does today, prints "Told N of M", and stops serving that team. If no active team is left, the agent stops after answering.
- `run --invite` while an agent runs: the agent makes a code for the chosen team, the command prints it and ends. The agent keeps one pending invite per team; a new one replaces the old. An incoming join is matched to the team whose pending secret it carries; the join message does not change. A used secret is remembered until it would have expired, so a second try still gets "already used", and a wrong secret uses up nothing. The line above the code says it works "while run keeps going on this PC" instead of "while this program keeps running".
- `run` while an agent runs: "an agent is already running for <folder>", exit code 1.
- The agent handles one changing request at a time; reads can run alongside.

### Stopping
On Ctrl-C, and also on closing the console window, logging off or shutting down on Windows, and SIGTERM or SIGHUP on Linux: stop taking requests, close every Iroh link cleanly so teammates see the PC go offline at once, delete `agent.json` and `agent.sock`, release the lock. After a crash the lock is free and the next process to take it clears the leftovers.

### Upgrading from 0.3
- Nothing to migrate. The team files and key are untouched; the new files exist only while an agent runs.
- Someone who never leaves `run` going sees no difference: every command takes the lock and works on the files as before.
- Stop `run` before updating. An old `run` still going takes no lock and cannot be seen by the new program: a new `run` started next to it would put the same key on the network twice. Other new commands work on the files directly, which is today's behaviour; the old `run`'s polling picks them up and `save_merged`'s re-read keeps a removal from being lost. The README and the release notes say this.
- A later agent with a different protocol number refuses newer commands with the restart message.

### Archiving
The deltas for `multi-team` and `team-membership` modify requirements that live in `add-team-invites`, `add-team-removal` and `add-multi-team`, none archived yet. Those three are archived first, in that order, then this one.

## Risks / Trade-offs

- [The channel lets any program running as this user remove members or leave teams] → such a program can already read the key and edit the team files, which are protected by the same user boundary. The channel adds no new power and never returns the key.
- [A job's Blender process later runs as this user] → the planned Blender sandbox in `render-hardening` must block the agent's socket or pipe as well as the key and team files.
- [Windows access list built wrong leaves the pipe open to other users] → a unit test checks the access list text, and the two-PC test adds a check from a second Windows account.
- [Another local user squats a Windows pipe name] → random name per start, first instance on the agent side, pid check and identification-only security on the client side, leftovers deleted by whoever takes the lock.
- [A hung agent makes every command wait] → commands give up after 60 seconds; Ctrl-C on the agent always works, and its lock goes with it.
- [Agent and fallback diverge] → both run the same functions; only who calls them changes. Integration tests run the main cases both ways.
- [Socket path too long on Linux] → clear error; shortcut above.
- [Data folder on a network drive or in a sync app, used by two PCs] → `run` warns for network drives; the README warns against both.

## Shortcuts

- `shortcut: an older run takes no lock, see above.`
- `shortcut: one socket location, see above.`
- `shortcut: an agent stops when the PC is out of all its teams, as run does today; keep it alive with no team when start-at-login lands.`

## Open Questions

None.
