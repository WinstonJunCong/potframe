## ADDED Requirements

### Requirement: Each PC has its own key
A PC SHALL create its own key the first time it creates or joins a team and SHALL keep using it afterwards. The key SHALL stay on that PC, SHALL NOT be printed, logged or sent to any other PC, and its file SHALL be readable only by the user who owns it where the system supports that. The PC's identity in a team SHALL be the public half of this key.

#### Scenario: Key is created once
- **WHEN** a PC creates a team and later runs again
- **THEN** it has the same identity both times

#### Scenario: Key never shown
- **WHEN** any command prints output or an invite code
- **THEN** the private key does not appear in it

### Requirement: Create a team
`create <team-name> <your-name>` SHALL create a team with a fresh random team id and this PC as its only member. A PC SHALL belong to at most one team, and `create` or `join` on a PC that already has a team SHALL fail without changing anything.

#### Scenario: New team
- **WHEN** `create studio alice` is run on a PC with no team
- **THEN** the team `studio` exists with one member, alice

#### Scenario: Already in a team
- **WHEN** `create` or `join` is run on a PC that already belongs to a team
- **THEN** an error says so and the existing team is unchanged

### Requirement: Invite codes expire and work once
A member PC that is running SHALL be able to create an invite code. The code SHALL expire 15 minutes after it is created and SHALL work for one join only. It SHALL carry the team id, a random one-time secret, the expiry time and the address of the PC that created it, and SHALL NOT contain the member list or any private key.

#### Scenario: Valid code
- **WHEN** a PC joins with a fresh code
- **THEN** the join succeeds

#### Scenario: Expired code
- **WHEN** a PC joins with a code older than 15 minutes
- **THEN** the join fails with a message that the code expired, and the PC stores no team data

#### Scenario: Used code
- **WHEN** a second PC tries a code that already admitted a PC
- **THEN** the join fails with a message that the code was already used, and the PC stores no team data

#### Scenario: Garbled code
- **WHEN** `join` is given text that is not a valid code
- **THEN** it fails with a message that the code is not valid, and no team data is stored

### Requirement: Join a team
`join <invite-code> <your-name>` SHALL connect to the PC that issued the code, prove it holds the code's secret, and on success store the team's id, name and member list. The PC that issued the code SHALL add the joining PC to its member list under the joining PC's own identity, which SHALL come from the authenticated connection and not from anything the joiner writes.

#### Scenario: Joined
- **WHEN** bob joins alice's team with a valid code
- **THEN** bob stores the team with both alice and bob as members, and alice's member list now includes bob

#### Scenario: Claiming someone else's identity
- **WHEN** a joining PC states an identity that differs from the key it connected with
- **THEN** the join is refused

### Requirement: Members can be listed
`members` SHALL print the team name and, for each member, the name and a short form of the identity, marking this PC. It SHALL work without a network connection.

#### Scenario: Offline listing
- **WHEN** `members` is run on a PC with no network
- **THEN** it lists the team and its members from what the PC has stored

### Requirement: Online status and list sharing
While `run` is active, a PC SHALL accept requests only from current members of its team, and SHALL keep one open connection to each other member, reconnecting by itself within a few seconds when a connection ends or fails. It SHALL report a member as online while a connection to or from that member is alive and offline when none is, printing a line when the state changes. A connection SHALL end when nothing has been received on it for 12 seconds, so a short network blip does not mark a member offline. While connected, members SHALL exchange member lists every 5 seconds, so that every member learns of members who joined elsewhere. A member SHALL be able to update the stored address only of itself, never of another member.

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
