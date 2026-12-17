## ADDED Requirements

### Requirement: Team program is built too
Every build SHALL build and test both `potframe-send` and `potframe-team` for Windows (x86-64) and Linux (x86-64). Files SHALL be named `<program>-windows-x86_64.exe` and `<program>-linux-x86_64.tar.gz`, and a version tag SHALL attach all four to the release.

#### Scenario: Tag pushed
- **WHEN** a version tag is pushed and all builds and tests pass
- **THEN** the release has the four files attached

### Requirement: Build on pull requests and by hand
A separate build workflow SHALL run on pull requests, on pushes to `main` and when started by hand on any branch. It SHALL keep the four files as downloadable run artifacts and SHALL NOT create a release.

#### Scenario: Pull request
- **WHEN** a pull request is opened or updated
- **THEN** the programs are built and tested on both systems and the four files are downloadable from the run, with no release created

#### Scenario: Manual run on a branch
- **WHEN** the build workflow is started by hand on a branch
- **THEN** the same four artifacts are available

## MODIFIED Requirements

### Requirement: Only triggered deliberately
The release workflow SHALL run only on version tags. It SHALL call the build workflow and publish only if every build and test passed. Only the publishing step SHALL have write access to repository contents.

#### Scenario: Normal push
- **WHEN** a commit is pushed to a branch without a version tag
- **THEN** the release workflow does not run, and no release is created
