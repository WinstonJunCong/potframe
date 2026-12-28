## ADDED Requirements

### Requirement: One agent per data folder
`potframe-team run` SHALL be the agent. At most one agent SHALL run per data folder, proven by an exclusive lock on `agent.lock` in that folder that the agent holds for as long as it runs. The lock SHALL be released when the agent ends for any reason, including a crash. `agent.lock` SHALL never be deleted or replaced once made. `run` started while an agent is already running SHALL fail with a message that says so and SHALL change nothing.

#### Scenario: Second run
- **WHEN** `run` is active and the user starts `run` again on the same data folder
- **THEN** the second one says an agent is already running and exits with an error, and the first keeps running

#### Scenario: After a crash
- **WHEN** the agent was killed without a chance to clean up and the user starts `run` or any other command
- **THEN** it works normally, deletes `agent.json` and `agent.sock` left behind, and keeps `agent.lock`

### Requirement: The agent is the only writer
While an agent runs, it SHALL be the only program that writes the team files and the only program with a network endpoint using the PC's key. Commands run while the agent is running SHALL NOT change any file in the data folder or open their own network endpoint; they SHALL ask the agent.

#### Scenario: Join while the agent runs
- **WHEN** the agent is running and the user runs `join <code> bob`
- **THEN** the agent makes the join with its own endpoint and saves the team, and no second endpoint with the PC's key is started

### Requirement: One writer inside the agent
Inside the agent, every change to a team, from a command or from the network, SHALL be applied and saved by one writer in the order it arrived. A command request whose client has gone away before its turn SHALL be skipped.

#### Scenario: Remove while a list swap arrives
- **WHEN** the agent is running, the user runs `remove bob`, and at the same moment a teammate's list swap brings a new member
- **THEN** the saved team file has both the removal and the new member

#### Scenario: Command gave up
- **WHEN** a command's request is still waiting its turn and the user presses Ctrl-C on the command
- **THEN** the agent never applies that request

### Requirement: Team files survive a crash
A save of a team file SHALL leave either the old file or the new one if the program or the PC stops during the save, never an empty or partial file. A leftover temporary file from an interrupted save SHALL NOT stop the team from loading.

#### Scenario: Leftover temporary file
- **WHEN** a team folder holds a `team.json.tmp` from an interrupted save and the user runs `members`
- **THEN** the team loads from `team.json` as usual

### Requirement: No network port for commands
Commands SHALL reach the agent over a local channel only: a Unix socket inside the private data folder on Linux, a named pipe on Windows. The agent SHALL NOT listen on any TCP or UDP port for commands, including on the loopback address, and the channel SHALL never return the PC's private key.

#### Scenario: Ports in use
- **WHEN** the agent is running and the open ports of its process are listed
- **THEN** the only ones are those of the Iroh endpoint for teammates

### Requirement: Only the folder's owner on Linux
On Linux the agent's socket SHALL be inside the data folder, which only its owner can open, and the agent SHALL refuse a client whose user id differs from the data folder's owner, which today is the user running the agent.

#### Scenario: Another user on Linux
- **WHEN** a different user account on the same PC tries to connect to the agent's socket
- **THEN** the connection is refused and the agent does nothing

### Requirement: Only the folder's owner on Windows
On Windows the agent's pipe SHALL get a new random name each time the agent starts, SHALL grant access only to the data folder's owner (today the user running the agent), SHALL refuse remote clients, and SHALL fail to start rather than share a pipe name that already exists. A command SHALL connect with identification-only security.

#### Scenario: Another user on Windows
- **WHEN** a different user account on the same PC tries to open the agent's pipe
- **THEN** access is denied and the agent does nothing

#### Scenario: Elevated and normal
- **WHEN** the agent runs elevated and the same user runs a command without elevation, or the other way round
- **THEN** the command reaches the agent

### Requirement: The agent proves who it is
Each time it starts, the agent SHALL make a random token, keep it in `agent.json` in the private data folder, and send it first on every connection. A command SHALL send nothing to a channel whose token differs from `agent.json`.

#### Scenario: Pipe name taken by someone else
- **WHEN** a leftover `agent.json` names a pipe that another process now serves
- **THEN** the command sends that pipe nothing and says the agent could not be reached

### Requirement: The agent's handles stay with it
The lock on `agent.lock`, the local channel and the Iroh endpoint SHALL NOT be passed on to child processes started by the agent.

#### Scenario: Child outlives the agent
- **WHEN** the agent has started a child process and the agent is killed while the child keeps running
- **THEN** the next `run` gets the lock and starts normally

### Requirement: Commands ask the running agent
While an agent runs, `create`, `join`, `teams`, `members`, `remove`, `leave` and `run --invite` SHALL send their words to it and print what it answers, with the same wording and exit codes as when they work on their own, except the line above an invite code. Lines SHALL be printed as they happen. A command with wrong or missing words SHALL print its usage line without asking the agent. If the agent stops before it has answered, the command SHALL say so and exit with an error.

#### Scenario: Members with the agent running
- **WHEN** the agent is running and the user runs `members`
- **THEN** the output is the same as `members` prints with no agent running

#### Scenario: Error from the agent
- **WHEN** the agent is running and the user runs `remove nobody`
- **THEN** the command prints the same error as without an agent and exits with an error code

#### Scenario: Agent stops mid-request
- **WHEN** the agent is stopped while it is working on a `join`
- **THEN** the command says the agent stopped before answering and exits with an error

### Requirement: Changes take effect at once
A team created or joined through the agent SHALL be served at once, without restarting `run`. A removal made through the agent SHALL be sent to online members, and to the removed PC on any open link, without waiting for the next regular list swap.

#### Scenario: Join a second team while running
- **WHEN** the agent is running for team studio and the user joins team class
- **THEN** the agent starts connecting to class's members straight away and `run` prints their online lines

#### Scenario: Removal reaches an online member before the next regular swap
- **WHEN** alice's agent is connected to carol and alice runs `remove bob`
- **THEN** carol has the removal before the next regular list swap would have carried it

### Requirement: Invites from a running agent
`run --invite` while an agent runs SHALL ask that agent for a code for the chosen team, print it and end. The agent SHALL keep one pending invite per team, a new one replacing the old, and SHALL accept a join for whichever team's pending invite it matches. A used code SHALL still be refused as already used until it would have expired, and a wrong code SHALL use up no invite.

#### Scenario: Invite while running
- **WHEN** the agent is running and the user runs `run --invite --team studio`
- **THEN** a code is printed, the command ends, and the running agent admits one PC with it within 15 minutes

#### Scenario: Code used twice
- **WHEN** a second PC tries a code that the running agent already accepted
- **THEN** the join fails with a message that the code was already used

### Requirement: Commands work without an agent
When no agent runs, every command SHALL work on the files as it does without this change. A command SHALL make the data folder private and take the lock on `agent.lock` before it changes any file, and SHALL hold the lock until it is done.

#### Scenario: Remove with no agent
- **WHEN** no agent is running and the user runs `remove bob`
- **THEN** the removal is written to the team file as today and goes out the next time the agent runs

### Requirement: Waiting for a busy folder
When the lock is held by another program and no agent answers, a command SHALL say once that it is waiting, then keep trying both the lock and the agent: if the lock comes free it SHALL do its work on the files, and if an agent answers it SHALL ask the agent. After 60 seconds it SHALL stop with a message that the folder is busy, without touching the files.

#### Scenario: Agent starts during a command
- **WHEN** `leave` is working on the files without an agent and the user starts `run`
- **THEN** `run` says it is waiting and starts once `leave` is done; the two never write at the same time

#### Scenario: Agent exits during the wait
- **WHEN** a command is waiting and the agent stops after leaving its last team
- **THEN** the command takes the lock and does its work on the files

### Requirement: Folder of another user
On Linux a command SHALL refuse to start, before it changes anything, when the data folder belongs to a different user than the one running the command.

#### Scenario: Run with sudo
- **WHEN** the user's data folder belongs to them and they run a command as root with that folder
- **THEN** the command says the folder belongs to another user and changes nothing

### Requirement: Protocol must match
Every request SHALL carry a protocol number that changes whenever the request or answer changes. The agent SHALL refuse a request with a different number. The message SHALL say which side is older, and SHALL tell the user to restart `run` when the agent is older, or to use the newer program when the command is older. The token line and the parts of a message that carry the number, an error and the exit code SHALL stay the same in every later version.

#### Scenario: Agent from before an update
- **WHEN** an agent with an older protocol number is running and a newer `members` asks it
- **THEN** the command says the agent is older and how to restart it, and nothing changes

#### Scenario: Old command, new agent
- **WHEN** an agent with a newer protocol number is running and an older `members` asks it
- **THEN** the command says it is older than the agent and to use the newer program, and nothing changes

### Requirement: Clean stop
On Ctrl-C, on Ctrl-Break on Windows, and on SIGINT, SIGTERM or SIGHUP on Linux, the agent SHALL stop taking requests, close its network links, delete `agent.json` and `agent.sock`, and release the lock. On closing its window, logoff or shutdown on Windows it SHALL try the same. In every case, crash included, the lock SHALL go with the process.

#### Scenario: SIGTERM
- **WHEN** the agent is running on Linux, connected to bob, and receives SIGTERM
- **THEN** bob sees this PC go offline without waiting for the 12 second timeout, and no `agent.json` or `agent.sock` is left

### Requirement: Data folder on the PC's own disk
PotFrame's data folder, which holds the key and the team files, SHALL be kept on the PC's own disk; this SHALL NOT restrict where scenes, textures or renders are kept. `run`, `create` and `join` SHALL warn, then carry on, when the data folder is on a network drive or, under WSL, on the Windows disk. The README SHALL warn against putting the data folder in a network drive or a sync app such as OneDrive or Dropbox.

#### Scenario: Data folder on a network drive
- **WHEN** `POTFRAME_HOME` points to a folder on a network share and the user starts `run`
- **THEN** `run` prints the warning and then runs as usual

#### Scenario: Data folder on the local disk
- **WHEN** the data folder is in its default place on the PC's own disk and the user starts `run`
- **THEN** no warning is printed

#### Scenario: Project files on a shared drive
- **WHEN** the data folder is local and the user's scenes are on a shared project drive
- **THEN** no warning is printed

### Requirement: Windows data folder is not roamed
On Windows the default data folder SHALL be `%LOCALAPPDATA%\potframe`. When it has no key and `%APPDATA%\potframe` has one, the first command SHALL move the old folder's contents across once, under the lock, and say where the folder went.

#### Scenario: Upgrade on Windows
- **WHEN** a Windows PC with its data in `%APPDATA%\potframe` runs the new program
- **THEN** the key and teams are in `%LOCALAPPDATA%\potframe`, `teams` lists every team, and a second run moves nothing
