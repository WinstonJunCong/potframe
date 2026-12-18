## ADDED Requirements

### Requirement: Private key and team files
The PC's key file, its team file and the folder holding them SHALL be readable and writable only by the user account that runs the program, on Linux and on Windows. The program SHALL set this when it creates them and SHALL re-apply it when it loads them. If it cannot make them private, it SHALL stop with an error and not use the key.

#### Scenario: New folder on Linux
- **WHEN** a team is created on Linux
- **THEN** the folder has mode `0700` and the key and team files have mode `0600`

#### Scenario: File made too open
- **WHEN** the key file is group- or world-readable and the program starts
- **THEN** the program restores owner-only access before using it

#### Scenario: New folder on Windows
- **WHEN** a team is created on Windows
- **THEN** the folder is accessible only to the current user (and system accounts Windows always grants)

### Requirement: Say where the files are
The README SHALL say where the folder is on each system, what the files hold, that the key file must never be shared or copied to another PC, and that deleting the folder removes this PC from the team.

#### Scenario: Owner looks it up
- **WHEN** the owner reads the README
- **THEN** the folder path, the "never share" warning and the effect of deleting it are stated

### Requirement: Remove a member
Any member SHALL be able to remove another member with `remove <name>`. The removal SHALL be recorded in the team file with the time, SHALL work without `run` being active, and SHALL be picked up by a running `run` within a few seconds. A PC SHALL NOT be able to remove itself.

#### Scenario: Remove
- **WHEN** alice runs `remove bob`
- **THEN** `members` no longer lists bob and shows that bob was removed

#### Scenario: Remove yourself
- **WHEN** alice runs `remove alice`
- **THEN** it fails with a message that explains how to leave, and nothing changes

### Requirement: A removed PC is cut off
Once a PC has learned a member's removal it SHALL close its connections to that member and SHALL refuse it on every protocol, including joining, even if the removed PC still has its old key. Members SHALL pass removals to each other along with the member lists, and SHALL accept them only from current members.

#### Scenario: Connected PC removed
- **WHEN** alice removes bob while bob's `run` is connected to carol and alice
- **THEN** within a few seconds alice and carol show bob offline and refuse his connection attempts

#### Scenario: Member was offline
- **WHEN** carol was offline during the removal and later connects to alice
- **THEN** carol learns of the removal and also refuses bob

#### Scenario: Removed PC pushes its own list
- **WHEN** bob, removed, connects to carol and sends a member list
- **THEN** carol refuses him and changes nothing

### Requirement: Coming back needs a fresh invite
A removed PC SHALL be able to rejoin only with a new, unused, unexpired invite code. Invite codes SHALL stay single-use. A rejoin SHALL spread like a removal, so a later rejoin overrides an earlier removal.

#### Scenario: Rejoin
- **WHEN** bob, removed, runs `join` with a fresh code
- **THEN** he is a member again and the other members accept him after the next list exchange

#### Scenario: Old key, no invite
- **WHEN** bob, removed, tries to connect with his old key and no code
- **THEN** he is refused
