## ADDED Requirements

### Requirement: Links have time limits
A PC SHALL treat a list swap that gets no answer within 5 seconds as a dead connection and close it. On a connection it accepted, it SHALL close the connection when no next request arrives within 15 seconds. After its last answer on a connection (a refusal, or the answer to a join), it SHALL give the other side 5 seconds to read it and hang up, and then close the connection itself.

#### Scenario: Silent stranger
- **WHEN** a PC that is not a member connects to a running PC and sends nothing
- **THEN** the running PC closes the connection within about 15 seconds

#### Scenario: Refused stranger does not hang up
- **WHEN** a PC that is not a member sends a hello, reads the refusal and keeps the connection open
- **THEN** the running PC closes the connection about 5 seconds after its answer

### Requirement: Online only after a member answer
A PC SHALL report another member as online over a connection it dialled only after a list swap on that connection was answered as to a member (with the member list). An answer as to a removed PC (only the removals) SHALL close that connection. If this PC still counts itself as a member after taking in those removals, `run` SHALL say once, for the life of that link, that the other PC does not count this PC as a member.

#### Scenario: Two PCs disagree on membership
- **WHEN** alice counts bob as removed and bob counts himself as a member, and both run
- **THEN** neither shows the other online, and bob's `run` says that alice does not count this PC as a member

### Requirement: A bad team folder does not stop the others
Only folders in `teams/` SHALL be read as teams; other entries SHALL be skipped silently. A team whose `team.json` cannot be read SHALL be reported on standard error and skipped, and SHALL be left unchanged on disk; every command SHALL go on with the other teams.

#### Scenario: Stray file
- **WHEN** `teams/desktop.ini` exists next to two team folders
- **THEN** `teams` lists both teams

#### Scenario: Damaged team file
- **WHEN** one team's `team.json` is not valid JSON
- **THEN** `teams` lists the other teams, prints a warning that names the damaged one, and the damaged file is not changed

### Requirement: The join answer is checked
`join` SHALL save the team it receives only if its id is the team id in the invite code and is made of hex digits, the inviter is a member of it, and the joining PC is a member of it. Otherwise it SHALL fail and store nothing.

#### Scenario: Answer for another team
- **WHEN** the inviter answers with a team whose id differs from the one in the code
- **THEN** `join` fails and stores nothing

### Requirement: The invite code is not on the command line
`join <your-name>` SHALL read the invite code from standard input, and SHALL ask for it when standard input is a terminal. A `join` whose first word is an invite code SHALL fail with a usage error that says the code no longer goes on the command line, before anything is read or stored.

#### Scenario: Pasted code
- **WHEN** bob runs `join bob` and pastes alice's code
- **THEN** bob joins alice's team as before

#### Scenario: Old form
- **WHEN** bob runs `join pf1-... bob`
- **THEN** it fails with exit code 2, says the code no longer goes on the command line, and stores nothing
