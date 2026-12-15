## ADDED Requirements

### Requirement: Publish on a version tag
When a tag starting with `v` (for example `v0.1.0`) is pushed, the workflow SHALL build `potframe-send` for Windows (x86-64) and Linux (x86-64) and create a GitHub Release for that tag with both programs attached.

#### Scenario: Tag pushed
- **WHEN** the tag `v0.1.0` is pushed and the build and tests pass
- **THEN** a release named `v0.1.0` exists with one Windows file and one Linux file attached

### Requirement: Predictable file names
The attached files SHALL be named `potframe-send-windows-x86_64.exe` and `potframe-send-linux-x86_64.tar.gz`. The Linux archive SHALL contain the program with its executable permission set.

#### Scenario: Linux download
- **WHEN** the Linux archive is extracted
- **THEN** `potframe-send` is executable without running `chmod`

### Requirement: Runs with nothing else installed
The Windows program SHALL run on a standard Windows 10 or 11 PC without installing the Visual C++ runtime. The Linux program SHALL run on x86-64 Linux distributions with glibc 2.35 or newer.

#### Scenario: Clean Windows PC
- **WHEN** the `.exe` is run on a PC with no developer tools
- **THEN** it starts and prints its usage message

### Requirement: Nothing is published from a failing build
The workflow SHALL run the program's tests on both systems before publishing, and SHALL NOT create or change a release if the build or any test fails on either system.

#### Scenario: A test fails on Windows
- **WHEN** a test fails on the Windows runner
- **THEN** no release is created for the tag, and the workflow run is marked failed

### Requirement: Manual build without publishing
The workflow SHALL be startable by hand. A manual run SHALL build and test both programs and keep them as downloadable workflow artifacts, and SHALL NOT create a release.

#### Scenario: Manual run
- **WHEN** the workflow is started by hand on a branch
- **THEN** both programs are available as run artifacts and no release exists for it

### Requirement: Only triggered deliberately
The workflow SHALL run only on version tags and manual starts, not on ordinary pushes or pull requests. Only the publishing step SHALL have write access to repository contents.

#### Scenario: Normal push
- **WHEN** a commit is pushed to a branch without a version tag
- **THEN** the workflow does not run
