## MODIFIED Requirements

### Requirement: Clear errors for missing words
A command with a missing or wrong argument SHALL say which command and what is missing and show that command's usage line only. Only an unknown command SHALL list all commands.

#### Scenario: Join without a name
- **WHEN** the user types `potframe-team join`
- **THEN** the message says join needs your name, with join's usage line

#### Scenario: Join with the code on the command line
- **WHEN** the user types `potframe-team join pf1-abc` or `potframe-team join pf1-abc bob`
- **THEN** the message says the code no longer goes on the command line, with join's usage line

#### Scenario: Join with two words
- **WHEN** the user types `potframe-team join Bob Smith`
- **THEN** the message says join takes only your name and that the code is pasted when asked
