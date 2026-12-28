## MODIFIED Requirements

### Requirement: Version bump creates the tag
When `main`'s build workflow has passed on a commit pushed to `main` and that commit has a program version for which no `v<version>` tag exists, a workflow SHALL create that tag on that commit and start the release workflow on it. It SHALL do nothing when the build failed or was cancelled, when the build was not started by a push to `main` in this repository, or when the tag already exists. The four programs SHALL share one version: the workflow SHALL NOT tag when their versions differ.

#### Scenario: Bump merged
- **WHEN** a pull request that sets every program to version 0.3.0 is merged, `main`'s build passes on the merge commit, and `v0.3.0` does not exist
- **THEN** `v0.3.0` is created on the merge commit and the release workflow publishes the four files

#### Scenario: Bump with a failing build
- **WHEN** a commit on `main` sets a new version and `main`'s build fails on it
- **THEN** no tag is created

#### Scenario: No bump
- **WHEN** a push to `main` leaves the version as it was and its tag exists
- **THEN** no tag is created and no release runs

#### Scenario: Versions differ
- **WHEN** the programs do not all have the same version
- **THEN** the workflow fails with a message naming the programs and creates no tag

## ADDED Requirements

### Requirement: Every program is tested in CI
The build workflow SHALL run the tests of every program in the repository (`potframe-hash`, `potframe-render`, `potframe-send`, `potframe-team`) on Windows (x86-64) and Linux (x86-64), on every run. A release SHALL NOT be published unless all of them pass.

#### Scenario: Pull request
- **WHEN** a pull request changes `potframe-render`
- **THEN** its tests run on both systems in that pull request's build

### Requirement: Pinned actions
Every action used by a workflow SHALL be pinned to a full commit SHA, with the version it stands for in a comment on the same line.

#### Scenario: Review of a workflow
- **WHEN** someone reads a workflow file
- **THEN** every `uses:` line names a 40-character commit SHA and a version comment
