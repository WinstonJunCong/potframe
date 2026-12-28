## MODIFIED Requirements

### Requirement: Version bump creates the tag
When the build workflow has passed on a commit of `main` (started by a push or by hand on `main`, in this repository) and that commit has a program version for which no `v<version>` tag exists, a workflow SHALL create that tag on that commit and start the release workflow on it. Builds can finish out of order, so the tag SHALL go on the first commit with that version whose build passes, which may be a later commit than the bump. It SHALL do nothing when the build failed or was cancelled, or was started for anything but `main` in this repository. When the tag exists but has no release, it SHALL start the release workflow on it; otherwise it SHALL do nothing. The four programs SHALL share one version: the workflow SHALL NOT tag when their versions differ.

#### Scenario: Bump merged
- **WHEN** a pull request that sets every program to version 0.3.0 is merged, `main`'s build passes on the merge commit, and `v0.3.0` does not exist
- **THEN** `v0.3.0` is created on the merge commit (or a later commit of `main` whose build passed first) and the release workflow publishes the four files

#### Scenario: Bump with a failing build
- **WHEN** a commit on `main` sets a new version and `main`'s build fails on it
- **THEN** no tag is created on it, and the next commit on `main` whose build passes gets the tag

#### Scenario: Tag without a release
- **WHEN** the tag was pushed but starting the release failed, and the workflow runs again
- **THEN** it starts the release workflow on the existing tag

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
Every action from another repository used by a workflow SHALL be pinned to a full commit SHA, with the version it stands for in a comment on the same line. Reusable workflows from this repository (`./.github/workflows/...`) are exempt.

#### Scenario: Review of a workflow
- **WHEN** someone reads a workflow file
- **THEN** every `uses:` line that names another repository names a 40-character commit SHA and a version comment
