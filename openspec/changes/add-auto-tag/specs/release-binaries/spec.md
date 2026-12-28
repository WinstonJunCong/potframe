## ADDED Requirements

### Requirement: Version bump creates the tag
When a push to `main` has a program version for which no `v<version>` tag exists, a workflow SHALL create that tag on the pushed commit and start the release workflow on it. It SHALL do nothing when the tag already exists. The four programs SHALL share one version: the workflow SHALL NOT tag when their versions differ.

#### Scenario: Bump merged
- **WHEN** a pull request that sets every program to version 0.3.0 is merged and `v0.3.0` does not exist
- **THEN** `v0.3.0` is created on the merge commit and the release workflow publishes the four files

#### Scenario: No bump
- **WHEN** a push to `main` leaves the version as it was and its tag exists
- **THEN** no tag is created and no release runs

#### Scenario: Versions differ
- **WHEN** the programs do not all have the same version
- **THEN** the workflow fails with a message naming the programs and creates no tag

### Requirement: Release can be started on a tag by workflow
The release workflow SHALL also be startable by hand on a tag, with the same build, test and publish steps as when the tag is pushed. It SHALL NOT publish when started on anything but a tag.

#### Scenario: Started on a tag
- **WHEN** the release workflow is started with a tag as its ref
- **THEN** it builds, tests and publishes the release named after that tag

#### Scenario: Started on a branch
- **WHEN** the release workflow is started by hand on a branch
- **THEN** it builds and tests, and publishes nothing
