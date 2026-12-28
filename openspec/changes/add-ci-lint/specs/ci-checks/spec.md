## ADDED Requirements

### Requirement: Style and lint checks
On every pull request and every push to `main`, CI SHALL run `cargo fmt --check` for all four programs, and `cargo clippy --locked --all-targets` with warnings treated as errors for all four programs on Windows (x86-64) and Linux (x86-64). Any finding SHALL fail the check.

#### Scenario: Unformatted code
- **WHEN** a pull request changes a file that `cargo fmt` would reformat
- **THEN** the `fmt` check fails on that pull request

#### Scenario: Windows-only warning
- **WHEN** a pull request adds code under `#[cfg(windows)]` that clippy warns about
- **THEN** `clippy (windows-latest)` fails and `clippy (ubuntu-22.04)` still passes

### Requirement: Dependency licences and sources
On every pull request and every push to `main`, CI SHALL check every dependency of all four programs against `deny.toml`: its licence SHALL be on the allowed list (licences that can be shipped in a GPL-3.0 binary), no dependency SHALL use a wildcard version, and every dependency SHALL come from crates.io.

#### Scenario: Licence not allowed
- **WHEN** a pull request adds a dependency whose licence is not on the allowed list
- **THEN** the `deny` check fails and names the crate and its licence

### Requirement: Reports that never block
CI SHALL check the dependencies against published security advisories on pushes to `main`, by hand and weekly, and SHALL NOT run that check on pull requests. CI SHALL measure test coverage of all four programs on pushes to `main` and by hand, with a time limit per program, and show it in the run summary with the lcov files as an artifact. Neither report SHALL be part of `build.yml`, so neither can hold up a tag or a release.

#### Scenario: New advisory
- **WHEN** an advisory is published for a dependency
- **THEN** the next weekly run shows a failed `advisories` job, and pull requests are not affected

#### Scenario: Coverage hiccup
- **WHEN** a test fails or times out only under coverage
- **THEN** the run still passes, with a warning naming the program, and the lcov files of the programs that finished are still uploaded
