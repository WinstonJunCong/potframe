## MODIFIED Requirements

### Requirement: Create a team
`create <team-name> <your-name>` SHALL create a team with a fresh random team id and this PC as its only member. A PC SHALL be able to create more than one team and to join more than one team.

#### Scenario: New team
- **WHEN** `create studio alice` is run on a PC with no team
- **THEN** the team `studio` exists with one member, alice

#### Scenario: Create a second team
- **WHEN** a PC that is in team studio runs `create class alice`
- **THEN** a second team exists with its own id and folder
