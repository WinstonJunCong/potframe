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
While an agent runs, it SHALL be the only program that writes the team files and the only program with a network endpoint using the PC's key. Commands run while the agent is running SHALL NOT change any file in the data folder, including its permissions, and SHALL NOT open their own network endpoint; they SHALL ask the agent.

#### Scenario: Join while the agent runs
- **WHEN** the agent is running and the user runs `join bob` and pastes the code
- **THEN** the agent makes the join with its own endpoint and saves the team, and no second endpoint with the PC's key is started

### Requirement: One writer inside the agent
Inside the agent, every change to a team, from a command or from the network, SHALL be applied and saved by one writer in the order it arrived. The writer SHALL NOT wait on the network, and SHALL check a change against the team as it is when the change is applied. A command request whose client has gone away before its turn SHALL be skipped; a request that has started SHALL finish.

#### Scenario: Remove while a list swap arrives
- **WHEN** the agent is running, the user runs `remove bob`, and at the same moment a teammate's list swap brings a new member
- **THEN** the saved team file has both the removal and the new member

#### Scenario: Command gave up
- **WHEN** a command's request is still waiting its turn and the user presses Ctrl-C on the command
- **THEN** the agent never applies that request

#### Scenario: Ctrl-C during a join
- **WHEN** the agent has sent a join to the inviter and the user presses Ctrl-C on `join`
- **THEN** the agent still saves the team, so this PC and the inviter agree that it joined

#### Scenario: A slow join does not hold up teammates
- **WHEN** a `join` is waiting on an inviter that does not answer and a teammate's list swap arrives
- **THEN** the list swap is answered without waiting for the join

### Requirement: A failed save changes nothing
When the agent cannot save a team file, it SHALL leave the team in memory as it was. A command SHALL get the error and exit with an error code; a change from the network SHALL be dropped and taken again when it next arrives.

#### Scenario: Disk full during remove
- **WHEN** the agent cannot save the team file while the user runs `remove bob`
- **THEN** the command fails with the error, `members` still lists bob, and nothing is sent to teammates

### Requirement: Writes by older programs
While it runs, the agent SHALL notice when `team.json` was changed by another program, merge the members and removals in it as a list swap would, and print a warning that an older potframe-team changed the team file.

#### Scenario: Old remove next to a new agent
- **WHEN** the agent is running and a 0.3 `potframe-team remove bob` writes the team file
- **THEN** within a few seconds the agent has bob removed, warns about the older program, and does not undo the removal on its next save

### Requirement: Team files survive a crash
A save of a team file or of `agent.json` SHALL leave either the old file or the new one if the program or the PC stops during the save, never an empty or partial file. A leftover temporary file from an interrupted save SHALL NOT stop the team from loading.

#### Scenario: Leftover temporary file
- **WHEN** a team folder holds a `team.json.tmp` from an interrupted save and the user runs `members`
- **THEN** the team loads from `team.json` as usual

### Requirement: No network port for commands
Commands SHALL reach the agent over a local channel only: a Unix socket inside the private data folder on Linux, a named pipe on Windows. The agent SHALL NOT listen on any TCP or UDP port for commands, including on the loopback address, and the channel SHALL never return the PC's private key.

#### Scenario: Ports in use
- **WHEN** the agent is running and the open ports of its process are listed
- **THEN** the only ones are those of the Iroh endpoint for teammates

### Requirement: Only this user on Linux
On Linux the agent's socket SHALL be inside the data folder, which only the account the agent runs as can open, and the agent SHALL refuse a client whose user id differs from its own.

#### Scenario: Another user on Linux
- **WHEN** a different user account on the same PC tries to connect to the agent's socket
- **THEN** the connection is refused and the agent does nothing

### Requirement: Only this user on Windows
On Windows the data folder and the agent's pipe SHALL grant access only to the account the agent runs as, identified by its security id and not by a user name. The pipe SHALL get a new random name each time the agent starts, SHALL refuse remote clients, SHALL fail to start rather than share a pipe name that already exists, and SHALL never be left without an instance while the agent runs. A command SHALL connect with identification-only security. `run` SHALL refuse to start elevated.

#### Scenario: Another user on Windows
- **WHEN** a different user account on the same PC tries to open the agent's pipe
- **THEN** access is denied and the agent does nothing

#### Scenario: Elevated command, normal agent
- **WHEN** the agent runs normally and the same user runs a command from an elevated window
- **THEN** the command reaches the agent

#### Scenario: Elevated run
- **WHEN** the user starts `run` from an elevated window
- **THEN** it says to start it from a normal window and exits with an error

#### Scenario: Folder access list
- **WHEN** the data folder is created on Windows
- **THEN** its owner and only entry is the account running the program, read back by its security id

### Requirement: The agent proves who it is
Each time it starts, the agent SHALL make two random tokens, its own and a client token, and keep both in `agent.json` in the private data folder. It SHALL send its own token first on every connection. A command SHALL send nothing to a channel whose token differs from `agent.json`, and SHALL put the client token in its request. The agent SHALL refuse any request without the right client token, including one that only sends back the agent's own token.

#### Scenario: Pipe name taken by someone else
- **WHEN** a leftover `agent.json` names a pipe that another process now serves
- **THEN** the command sends that pipe nothing, keeps waiting as for a busy folder, and in the end says the agent could not be reached

#### Scenario: Request without the token
- **WHEN** a process that can open the channel sends a request without the token
- **THEN** the agent refuses it and changes nothing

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

#### Scenario: Leave and join again while running
- **WHEN** the agent is running, the PC leaves team studio, and later joins studio again with a fresh code
- **THEN** the same agent goes online in studio again without a restart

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

#### Scenario: Leave of the last team
- **WHEN** the agent is running for one team, the user runs `leave`, and a `members` request is queued behind it
- **THEN** `leave` prints how many members it told before the agent stops, and `members` then works on the files without an agent

### Requirement: Folder of another user
On Linux a command SHALL refuse to start, before it changes anything, when the data folder belongs to a different user than the one running the command.

#### Scenario: Run with sudo
- **WHEN** the user's data folder belongs to them and they run a command as root with that folder
- **THEN** the command says the folder belongs to another user and changes nothing

### Requirement: Protocol range
Every request SHALL carry a protocol number and the program version. The agent SHALL accept protocol numbers from the oldest it still supports to the newest it speaks, and SHALL refuse others with a message that says which side is older and what to do: restart `run` when the agent is older, use the newer program when the command is older. Adding a command or a kind of answer line SHALL NOT make older clients fail.

#### Scenario: Agent from before an update
- **WHEN** an agent whose newest protocol is older than the command's is running and that `members` asks it
- **THEN** the command says the agent is older and how to restart it, and nothing changes

#### Scenario: Old command, new agent
- **WHEN** an agent whose oldest supported protocol is newer than the command's is running, and that `members` asks it
- **THEN** the command says it is older than the agent and to use the newer program, and nothing changes

### Requirement: Stable message frame
A client SHALL ignore answer lines it does not know. The token line and the parts of a message that carry the token, the protocol number, the version, the command, output, an error, the busy mark, the exit code and the stopping mark SHALL stay the same in every later version. A stopping mark SHALL mean that the agent did nothing and the command goes back to waiting.

#### Scenario: Added command
- **WHEN** a newer agent that only added commands is running and an older `members` asks it
- **THEN** `members` works as usual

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
On Windows the default data folder SHALL be the user's local application data folder plus `potframe`, looked up from the system and not from an environment variable; if it cannot be found the command SHALL stop with an error.

#### Scenario: No folder found
- **WHEN** the system cannot give the local application data folder and `POTFRAME_HOME` is not set
- **THEN** the command stops with an error and makes no `potframe` folder where it was run

### Requirement: Moving the old Windows folder
When `POTFRAME_HOME` is not set and `%APPDATA%\potframe` holds files the new folder lacks, the first command SHALL move them across under the lock, the key last, so that a crash at any point is finished by the next start, and SHALL say where the folder went. It SHALL NOT move a key that another computer already moved.

#### Scenario: Upgrade on Windows
- **WHEN** a Windows PC with its data in `%APPDATA%\potframe` runs the new program
- **THEN** the key and teams are in `%LOCALAPPDATA%\potframe`, `teams` lists every team, and a second run moves nothing

#### Scenario: Crash during the move
- **WHEN** the move stops after `teams/` was copied but before `key`
- **THEN** the next command finishes the move and loses no team

#### Scenario: Key that roamed from another PC
- **WHEN** a second Windows PC with the same roaming login finds a key in `%APPDATA%\potframe` that another computer already moved
- **THEN** it moves nothing, starts with an empty data folder, and says this PC needs fresh invites
