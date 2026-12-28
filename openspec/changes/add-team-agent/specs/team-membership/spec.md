## MODIFIED Requirements

### Requirement: Remove a member
Any member SHALL be able to remove another member with `remove <name>`. The removal SHALL be recorded in the team file with the time and SHALL work without `run` being active. When `run` is active, the removal SHALL be made by it and sent to online members at once. A PC SHALL NOT be able to remove itself.

#### Scenario: Remove
- **WHEN** alice runs `remove bob`
- **THEN** `members` no longer lists bob and shows that bob was removed

#### Scenario: Remove while running
- **WHEN** alice's `run` is active and connected to carol, and alice runs `remove bob`
- **THEN** carol learns of the removal over the open connection without waiting for the next list swap

#### Scenario: Remove yourself
- **WHEN** alice runs `remove alice`
- **THEN** it fails with a message that explains how to leave, and nothing changes
