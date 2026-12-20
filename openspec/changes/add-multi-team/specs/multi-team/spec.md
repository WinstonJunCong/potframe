## ADDED Requirements

### Requirement: Several teams on one PC
A PC SHALL be able to belong to several teams. Each team's data SHALL be kept in its own folder under the PC's data folder, and the PC SHALL have one key for all teams. `join` SHALL add the team instead of refusing when the PC is already in another team.

#### Scenario: Second team
- **WHEN** a PC that is in team studio joins team class with a valid invite
- **THEN** `teams` lists both, and each team has its own folder

#### Scenario: Same name twice
- **WHEN** a PC is in two different teams that are both called studio
- **THEN** both are kept, the second folder name ends in a short part of its team id, and `--team` with the start of an id picks one

#### Scenario: Different names per team
- **WHEN** the PC joins team studio as winst and team class as winston
- **THEN** each team shows the name chosen for it

#### Scenario: Already in it
- **WHEN** a PC that is an active member of studio joins studio again
- **THEN** it is told it is already a member and nothing changes

### Requirement: Old single-team data moves over
When the program starts and finds a team file directly in the data folder, it SHALL move it into that team's folder, keep the key, and do nothing the next time.

#### Scenario: Upgrade
- **WHEN** a PC with the old layout starts the new program
- **THEN** its team is listed by `teams`, still works with `run`, and no data is lost

### Requirement: List teams
`teams` SHALL print one line per team with its name, this PC's name in it, the number of members and whether this PC has left or was removed. It SHALL work without a network.

#### Scenario: Teams offline
- **WHEN** `teams` is run with no network
- **THEN** it lists every team

### Requirement: Leave a team
`leave` SHALL record this PC's own removal in the chosen team, tell the members it can reach before disconnecting, and mark this PC out of that team. It SHALL keep the key and the team's folder, and a fresh invite code SHALL bring the PC back.

#### Scenario: Leave while connected
- **WHEN** bob runs `leave --team studio` while connected to alice
- **THEN** alice treats bob as removed from studio, bob's other teams are unaffected, and bob keeps his key

#### Scenario: Leave then rejoin
- **WHEN** bob later joins studio with a fresh invite
- **THEN** he is a member again

### Requirement: Choosing the team
`members`, `remove` and `run --invite` SHALL accept `--team <name>` (a team name or the start of its id). With one team it SHALL be optional. `members` without it SHALL list every team, grouped by team. `remove` and `run --invite` without it, with several teams, SHALL stop and list the team names. A name that matches two teams SHALL stop and list them.

#### Scenario: Members of all teams
- **WHEN** a PC in two teams runs `members`
- **THEN** both teams are listed, each with its own members

#### Scenario: Missing team
- **WHEN** a PC in two teams runs `remove bob`
- **THEN** it stops, says which teams exist and how to choose one

### Requirement: One run for all teams
One `run` SHALL keep the PC online in every team it is an active member of, with one network endpoint, and SHALL print which team a line is about when the PC has more than one team. A team the PC left or was removed from SHALL be skipped without stopping the others.

#### Scenario: Two teams online
- **WHEN** a PC in two teams runs `run` and a member of each team is running
- **THEN** both members are reported online, labelled with their team

#### Scenario: Left one team
- **WHEN** the PC has left studio and still runs `run`
- **THEN** it stays online in class and does not contact studio

### Requirement: Clear errors for missing words
A command with a missing or wrong argument SHALL say which command and what is missing and show that command's usage line only. Only an unknown command SHALL list all commands.

#### Scenario: Join without a name
- **WHEN** the user types `potframe-team join pf1-abc`
- **THEN** the message says join needs an invite code and a name, with join's usage line

## MODIFIED Requirements

### Requirement: One team per PC
A PC SHALL be able to create more than one team and to join more than one team. Creating a team SHALL give it a fresh random id.

#### Scenario: Create a second team
- **WHEN** a PC that is in team studio runs `create class alice`
- **THEN** a second team exists with its own id and folder
