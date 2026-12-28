## ADDED Requirements

### Requirement: Addresses work from another network
Before `run --invite` prints an invite code, and before `join` sends its request, the program SHALL wait up to 5 seconds for a connection to a relay, so the address it hands out includes the relay when one can be reached. When none can be reached in that time, it SHALL go on with the local address.

#### Scenario: PCs in different homes
- **WHEN** PC 1 prints an invite code and PC 2 joins from another home network
- **THEN** PC 2 reaches PC 1 through the relay named in the code, without waiting on address lookup

#### Scenario: No internet
- **WHEN** a PC has no internet and runs `run --invite`
- **THEN** it prints the code after at most 5 seconds, and a PC on the same network can join with it
