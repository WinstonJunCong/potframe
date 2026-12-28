## ADDED Requirements

### Requirement: Tickets work from another network
Before `send` prints a ticket, it SHALL wait up to 5 seconds for a connection to a relay, so the ticket includes the relay when one can be reached. When none can be reached in that time, it SHALL print a ticket with the local address.

#### Scenario: Receiver in another home
- **WHEN** a ticket is printed on PC 1 and used on PC 2 in another home
- **THEN** PC 2 reaches PC 1 through the relay named in the ticket
