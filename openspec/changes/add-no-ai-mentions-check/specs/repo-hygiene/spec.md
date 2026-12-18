## ADDED Requirements

### Requirement: No AI tool mentions in pull requests
A check SHALL run on every pull request when it is opened, edited, updated or reopened. It SHALL fail if the title, the description or any commit message of the pull request contains, case-insensitively, the name of an AI coding tool or its maker, or a `Co-Authored-By` line. The failure message SHALL say where the match is (title, description or the commit) and show the matching line.

#### Scenario: Clean pull request
- **WHEN** the title, description and all commit messages contain no such text
- **THEN** the check passes

#### Scenario: Footer in the description
- **WHEN** the description ends with a "generated with" footer naming an AI tool
- **THEN** the check fails and names the description

#### Scenario: Co-author line in a commit
- **WHEN** one commit message contains a `Co-Authored-By` line
- **THEN** the check fails and names that commit

#### Scenario: Fixed by editing
- **WHEN** the offending text is removed from the description
- **THEN** the check runs again and passes

### Requirement: Separate from the build checks
The check SHALL be its own workflow, so the build checks do not depend on it and it can be made required separately.

#### Scenario: Build only
- **WHEN** the build workflow runs
- **THEN** it does not run or wait for this check
