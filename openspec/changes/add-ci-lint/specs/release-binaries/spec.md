## ADDED Requirements

### Requirement: One pinned Rust version
Every build, test, lint and release SHALL use the Rust version named in `rust-toolchain.toml` at the repository root. Changing the Rust version SHALL be a change to that file.

#### Scenario: New Rust release
- **WHEN** a new stable Rust is released and `rust-toolchain.toml` is unchanged
- **THEN** CI and releases keep using the pinned version

### Requirement: Release files start without extra installs
The build workflow SHALL check the files it packages: the Linux program SHALL start (print its usage and exit with code 2) in a bare `ubuntu:22.04` container, and the run summary SHALL show the newest glibc version it needs; the Windows program SHALL NOT depend on a Visual C++ runtime DLL.

#### Scenario: Dynamic C runtime slips in
- **WHEN** a change makes the Windows `.exe` depend on `vcruntime140.dll`
- **THEN** that program's `build (windows-latest, ...)` job fails
