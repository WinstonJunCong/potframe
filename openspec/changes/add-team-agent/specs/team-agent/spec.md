## ADDED Requirements

### Requirement: One agent per data folder
`potframe-team run` SHALL be the agent. At most one agent SHALL run per data folder, proven by an exclusive lock on `agent.lock` in that folder that the agent holds for as long as it runs. The lock SHALL be released when the agent ends for any reason, including a crash. `run` started while an agent is already running SHALL fail with a message that says so and SHALL change nothing.

#### Scenario: Second run
- **WHEN** `run` is active and the user starts `run` again on the same data folder
- **THEN** the second one says an agent is already running and exits with an error, and the first keeps running

#### Scenario: After a crash
- **WHEN** the agent was killed without a chance to clean up and the user starts `run` or any other command
- **THEN** it works normally and deletes the files the old agent left behind

### Requirement: The agent is the only writer
While an agent runs, it SHALL be the only program that writes the team files and the only program with a network endpoint using the PC's key. Commands run while the agent is running SHALL NOT change any file in the data folder or open their own network endpoint; they SHALL ask the agent.

#### Scenario: Join while the agent runs
- **WHEN** the agent is running and the user runs `join <code> bob`
- **THEN** the agent makes the join with its own endpoint and saves the team, and no second endpoint with the PC's key is started

#### Scenario: Remove while the agent runs
- **WHEN** the agent is running and the user runs `remove bob`
- **THEN** the agent records and saves the removal, and no other program writes the team file

### Requirement: No network port for commands
Commands SHALL reach the agent over a local channel only: a Unix socket inside the private data folder on Linux, a named pipe on Windows. The agent SHALL NOT listen on any TCP or UDP port for commands, including on the loopback address, and the channel SHALL never return the PC's private key.

#### Scenario: Ports in use
- **WHEN** the agent is running and the open ports of its process are listed
- **THEN** the only ones are those of the Iroh endpoint for teammates

### Requirement: Only this user on Linux
On Linux the agent's socket SHALL be inside the data folder, which only the owner can open, and the agent SHALL refuse a client whose user id differs from its own.

#### Scenario: Another user on Linux
- **WHEN** a different user account on the same PC tries to connect to the agent's socket
- **THEN** the connection is refused and the agent does nothing

### Requirement: Only this user on Windows
On Windows the agent's pipe SHALL get a new random name each time the agent starts, SHALL grant access to the agent's own user account only, SHALL refuse remote clients, and SHALL fail to start rather than share a pipe name that already exists. A command SHALL connect with identification-only security and SHALL refuse a pipe whose server process is not the agent named in `agent.json`.

#### Scenario: Another user on Windows
- **WHEN** a different user account on the same PC tries to open the agent's pipe
- **THEN** access is denied and the agent does nothing

#### Scenario: Pipe name taken by someone else
- **WHEN** a leftover `agent.json` names a pipe that another process now serves
- **THEN** the command refuses that pipe, sends it nothing, and says the agent could not be reached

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

#### Scenario: Removal reaches an online member quickly
- **WHEN** alice's agent is connected to carol and alice runs `remove bob`
- **THEN** carol has the removal in under 5 seconds

### Requirement: Invites from a running agent
`run --invite` while an agent runs SHALL ask that agent for a code for the chosen team, print it and end. The agent SHALL keep one pending invite per team, a new one replacing the old, and SHALL accept a join for whichever team's pending invite it matches. A used code SHALL still be refused as already used until it would have expired, and a wrong code SHALL use up no invite.

#### Scenario: Invite while running
- **WHEN** the agent is running and the user runs `run --invite --team studio`
- **THEN** a code is printed, the command ends, and the running agent admits one PC with it within 15 minutes

#### Scenario: Code used twice
- **WHEN** a second PC tries a code that the running agent already accepted
- **THEN** the join fails with a message that the code was already used

### Requirement: Commands work without an agent
When no agent runs, every command SHALL work on the files as it does without this change. A command SHALL make the data folder private and take the lock on `agent.lock` before it changes any file, and SHALL hold the lock until it is done, so an agent cannot start and write at the same time. When the lock is held by another program, a command SHALL wait up to 60 seconds for it, saying it is waiting, and SHALL then stop with a message that the folder is busy without touching the files.

#### Scenario: Remove with no agent
- **WHEN** no agent is running and the user runs `remove bob`
- **THEN** the removal is written to the team file as today and goes out the next time the agent runs

#### Scenario: Agent starts during a command
- **WHEN** `leave` is working on the files without an agent and the user starts `run`
- **THEN** `run` says it is waiting and starts once `leave` is done; the two never write at the same time

### Requirement: Protocol must match
Every request SHALL carry a protocol number that changes whenever the request or answer changes. The agent SHALL refuse a request with a different number, with a message that names both numbers and says to stop `run` and start it again. The parts of a message that carry the number, an error and the exit code SHALL stay the same in every later version.

#### Scenario: Agent from before an update
- **WHEN** an agent with an older protocol number is running and a newer `members` asks it
- **THEN** the command prints that the protocols differ and how to restart the agent, and nothing changes

### Requirement: Clean stop
On Ctrl-C, on closing its window, on logoff or shutdown on Windows, and on SIGTERM or SIGHUP on Linux, the agent SHALL stop taking requests, close its network links, delete the files it made for the channel and release the lock.

#### Scenario: Ctrl-C
- **WHEN** the agent is running, connected to bob, and the user presses Ctrl-C
- **THEN** bob sees this PC go offline without waiting for the 12 second timeout, and a following `members` works on the files without an agent

### Requirement: Data folder on the PC's own disk
PotFrame's data folder, which holds the key and the team files, SHALL be kept on the PC's own disk; this SHALL NOT restrict where scenes, textures or renders are kept. At start, `run` SHALL warn, then carry on, when the data folder is on a network drive. The README SHALL warn against putting the data folder in a network drive or a sync app such as OneDrive or Dropbox.

#### Scenario: Data folder on a network drive
- **WHEN** `POTFRAME_HOME` points to a folder on a network share and the user starts `run`
- **THEN** `run` prints the warning and then runs as usual

#### Scenario: Data folder on the local disk
- **WHEN** the data folder is in its default place on the PC's own disk and the user starts `run`
- **THEN** no warning is printed

#### Scenario: Project files on a shared drive
- **WHEN** the data folder is local and the user's scenes are on a shared project drive
- **THEN** no warning is printed
