## MODIFIED Requirements

### Requirement: One run for all teams
One `run` SHALL keep the PC online in every team it is an active member of, with one network endpoint, and SHALL print which team a line is about when the PC has more than one team. A team the PC left or was removed from SHALL be skipped without stopping the others. A team created or joined while `run` is active SHALL be served by that same `run` without a restart.

#### Scenario: Two teams online
- **WHEN** a PC in two teams runs `run` and a member of each team is running
- **THEN** both members are reported online, labelled with their team

#### Scenario: Left one team
- **WHEN** the PC has left studio and still runs `run`
- **THEN** it stays online in class and does not contact studio

#### Scenario: Team joined while running
- **WHEN** `run` is active and the PC joins another team
- **THEN** the same `run` goes online in the new team as well
