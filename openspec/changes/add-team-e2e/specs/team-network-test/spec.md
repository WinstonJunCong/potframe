## ADDED Requirements

### Requirement: Two machines form a team over the internet
CI SHALL build `potframe-team`, `potframe-send` and `potframe-hash` with the release settings on a Linux and a Windows runner and SHALL check, over the internet with Iroh's public relay: the Windows machine joins the Linux machine's team with an invite code given on standard input; each prints `online:` for the other; on both, the member list holds exactly the two of them; a file sent from Linux arrives on Windows with the same BLAKE3 hash from the transfer, from Windows' `potframe-hash` and from Linux's `potframe-hash`; after Linux removes Windows, Windows' `run` reports the removal and ends, and Linux reports Windows offline again and lists only itself. The workflow SHALL NOT be part of `build.yml`, so it can never hold up a tag or a release.

#### Scenario: Pull request changes the team code
- **WHEN** a pull request changes `potframe-team`
- **THEN** the `team-net` workflow runs both machines through the steps above and reports the result on the pull request

#### Scenario: A stranger used the code first
- **WHEN** someone outside the run joins with the invite code before the Windows machine
- **THEN** Windows' join is refused or the member list holds a third name, and the test fails

### Requirement: The invite code stays secret in CI
The invite code SHALL NOT appear in any log or artifact in readable form, and failure logs SHALL hold no key or token file. It SHALL travel between the two jobs only encrypted to a key pair made in that run, whose private half never leaves the Windows job.

#### Scenario: Someone downloads the run's artifacts
- **WHEN** anyone downloads the invite artifact while the run is going
- **THEN** they get only ciphertext they cannot open, and the failure logs leave out the code and the key files

### Requirement: Relay outage skips the test
Before the two machines start, CI SHALL check Iroh's default relays. When none answers, the test SHALL be skipped with a warning instead of failing.

#### Scenario: Iroh's relay is down
- **WHEN** none of Iroh's default relays answers
- **THEN** the Linux and Windows jobs are skipped and the run shows a warning naming the relays that did not answer
