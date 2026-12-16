## ADDED Requirements

### Requirement: Team program is built too
Every build of the workflow SHALL build and test both `potframe-send` and `potframe-team` for Windows (x86-64) and Linux (x86-64). Files SHALL be named `<program>-windows-x86_64.exe` and `<program>-linux-x86_64.tar.gz`, and a version tag SHALL attach all four to the release.

#### Scenario: Manual run on a branch
- **WHEN** the workflow is started by hand on a branch
- **THEN** four artifacts are downloadable from the run, and no release is created

#### Scenario: Tag pushed
- **WHEN** a version tag is pushed and all builds and tests pass
- **THEN** the release has the four files attached
