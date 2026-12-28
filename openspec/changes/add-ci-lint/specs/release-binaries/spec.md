## ADDED Requirements

### Requirement: One pinned Rust version
Every build, test, lint and release SHALL use the Rust version named in `rust-toolchain.toml` at the repository root. Changing the Rust version SHALL be a change to that file.

#### Scenario: New Rust release
- **WHEN** a new stable Rust is released and `rust-toolchain.toml` is unchanged
- **THEN** CI and releases keep using the pinned version

## MODIFIED Requirements

### Requirement: Runs with nothing else installed
The Windows program SHALL run on a standard Windows 10 or 11 PC without installing the Visual C++ runtime. The Linux program SHALL run on x86-64 Linux distributions with glibc 2.35 or newer. The build workflow SHALL check this on the files it packages: the Linux program SHALL start (print its usage and exit with code 2) in a bare `ubuntu:22.04` container with no network, and the run summary SHALL show the newest glibc version it needs; the Windows program SHALL NOT depend on a Visual C++ runtime DLL.

#### Scenario: Clean Windows PC
- **WHEN** the `.exe` is run on a PC with no developer tools
- **THEN** it starts and prints its usage message

#### Scenario: Dynamic C runtime slips in
- **WHEN** a change makes the Windows `.exe` depend on `vcruntime140.dll`
- **THEN** that program's `build (windows-latest, ...)` job fails

#### Scenario: Extra Linux library slips in
- **WHEN** a change makes the Linux program need a shared library that a bare `ubuntu:22.04` does not have
- **THEN** that program's `build (ubuntu-22.04, ...)` job fails
