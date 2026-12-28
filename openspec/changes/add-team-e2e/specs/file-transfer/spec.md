## ADDED Requirements

### Requirement: Tickets work from another network
Before `send` prints a ticket, it SHALL wait up to 8 seconds for a connection to a relay, so the ticket includes the relay when one can be reached. When none can be reached in that time, it SHALL say so on stderr and print a ticket with the local address.

#### Scenario: Receiver in another home
- **WHEN** a ticket is printed on PC 1 and used on PC 2 in another home
- **THEN** the ticket holds PC 1's relay address, and PC 2 reaches PC 1 with it
