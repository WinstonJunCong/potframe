## MODIFIED Requirements

### Requirement: Choosing the team
`members`, `remove`, `leave` and `run --invite` SHALL accept `--team <name>` (a team name or the start of its id). `members` SHALL choose among every team on the PC, and without `--team` SHALL list every team, grouped by team. `remove`, `leave` and `run --invite` SHALL choose only among the teams the PC is still a member of: with one such team `--team` SHALL be optional, and with several they SHALL stop and list only those teams. A `--team` that matches only a team the PC left or was removed from SHALL say that the PC left or was removed from it and how to come back. A name that matches two teams the PC is still in SHALL stop and list them; a name shared by a team the PC is in and one it is out of SHALL pick the one it is in. `run --invite --team <name>` SHALL not mention other teams the PC is out of.

#### Scenario: Members of all teams
- **WHEN** a PC in two teams runs `members`
- **THEN** both teams are listed, each with its own members

#### Scenario: Missing team
- **WHEN** a PC in two teams runs `remove bob`
- **THEN** it stops, says which teams exist and how to choose one

#### Scenario: A team the PC already left
- **WHEN** a PC that left studio and is still in class runs `leave --team studio`
- **THEN** it is told it left studio and needs a new invite code to come back, and nothing changes

#### Scenario: Only one team left to choose
- **WHEN** a PC that left studio and is still in class runs `leave`
- **THEN** it leaves class without being asked which team

#### Scenario: Invite for one team
- **WHEN** a PC that left studio runs `run --invite --team class`
- **THEN** it prints the invite code for class and says nothing about studio
