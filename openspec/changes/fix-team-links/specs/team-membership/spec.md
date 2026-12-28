## MODIFIED Requirements

### Requirement: Join a team
`join <your-name>` SHALL read the invite code from standard input, asking for it when standard input is a terminal, and SHALL NOT take it on the command line, where other users of the PC can read it. A `join` whose first word is an invite code SHALL fail with a usage error that says why, before anything is read or stored. `join` SHALL connect to the PC that issued the code, prove it holds the code's secret, and on success store the team's id, name and member list. The PC that issued the code SHALL add the joining PC to its member list under the joining PC's own identity, which SHALL come from the authenticated connection and not from anything the joiner writes. The joining PC SHALL store the answer only if its team id is the one in the code and is made of hex digits, the inviter is a member of it, and the joining PC is a member of it; otherwise it SHALL fail and store nothing.

#### Scenario: Joined
- **WHEN** bob runs `join bob` and pastes a valid code for alice's team
- **THEN** bob stores the team with both alice and bob as members, and alice's member list now includes bob

#### Scenario: Claiming someone else's identity
- **WHEN** a joining PC states an identity that differs from the key it connected with
- **THEN** the join is refused

#### Scenario: Code on the command line
- **WHEN** bob runs `join pf1-... bob`
- **THEN** it fails with exit code 2, says the code no longer goes on the command line, and stores nothing

#### Scenario: Answer for another team
- **WHEN** the inviter answers with a team whose id differs from the one in the code, or without the joining PC in it
- **THEN** `join` fails and stores nothing

### Requirement: Online status and list sharing
While `run` is active, a PC SHALL accept requests only from current members of its team, and SHALL keep an open connection to each other member, reconnecting by itself within a few seconds when a connection ends or fails. It SHALL report a member as online while a connection to or from that member is alive and offline when none is, printing a line when the state changes; a connection this PC dialled SHALL count only after a list swap on it was answered as to a member (with the member list). A connection SHALL end when nothing has been received on it for 12 seconds, so a short network blip does not mark a member offline. While connected, members SHALL exchange member lists every 5 seconds, so that every member learns of members who joined elsewhere. A member SHALL be able to update the stored address only of itself, never of another member.

Time limits: a list swap with no answer within 5 seconds SHALL end its connection. A connection this PC accepted SHALL be closed when its next request does not arrive within 15 seconds. Writing an answer SHALL take at most 5 seconds. After its last answer on a connection (a refusal, or the answer to a join) the PC SHALL wait at most 5 seconds for the other side to receive it and at most 5 more for it to hang up, then close the connection itself.

An answer as to a removed PC (only the removals) SHALL close that connection. If this PC still counts itself as a member after taking in those removals, `run` SHALL say once, for the life of that link, that the other PC does not count this PC as a member, and SHALL wait 30 seconds instead of 1 between tries on that link.

#### Scenario: Online and offline
- **WHEN** bob's `run` starts, stops (even by losing power or network), and starts again while alice's `run` is active
- **THEN** alice's output reports bob online, then offline within about 12 seconds of the last sign of life, then online again without alice doing anything

#### Scenario: Learning of a new member
- **WHEN** carol joins through bob's invite while alice's `run` is active
- **THEN** alice's member list later includes carol, without alice having issued the invite

#### Scenario: Stranger asks
- **WHEN** a PC that is not a member contacts a running PC
- **THEN** it is refused and learns nothing about the team

#### Scenario: A member lies about another's address
- **WHEN** a member sends a list that gives a different address for another member
- **THEN** the receiving PC keeps the address it already has for that other member

#### Scenario: Two PCs disagree on membership
- **WHEN** alice counts bob as removed and bob counts himself as a member, and both run
- **THEN** neither shows the other online, and bob's `run` says that alice does not count this PC as a member

#### Scenario: Silent stranger
- **WHEN** a PC that is not a member connects and sends nothing
- **THEN** the running PC closes the connection within about 15 seconds

#### Scenario: Stranger that does not hang up or does not read
- **WHEN** a PC that is not a member sends a request and then keeps the connection open, or never reads the answer
- **THEN** the running PC closes the connection within about 10 seconds of its answer

## ADDED Requirements

### Requirement: A bad team folder does not stop the others
Only folders in `teams/` SHALL be read as teams. Regular files there SHALL be skipped silently; a link SHALL be skipped with a warning and not followed. A team whose `team.json` is not valid SHALL be reported on standard error and skipped, and SHALL be left unchanged on disk; every command SHALL go on with the other teams, and a new team SHALL NOT be saved into that folder. A folder that cannot be made private SHALL still stop the command, as "Private key and team files" requires.

#### Scenario: Stray file
- **WHEN** `teams/desktop.ini` exists next to two team folders
- **THEN** `teams` lists both teams

#### Scenario: Damaged team file
- **WHEN** one team's `team.json` is not valid JSON
- **THEN** `teams` lists the other teams, prints a warning that names the damaged one, and the damaged file is not changed
