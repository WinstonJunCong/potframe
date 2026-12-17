# Tasks

## 1. Workflows
- [x] 1.1 `build.yml`: triggers (pull request, push to main, manual, callable), four-job matrix, artifacts with the specified names. Verify: the YAML parses and the matrix gives four jobs (actionlint was not run).
- [x] 1.2 `release.yml`: tags only, calls `build.yml`, publish job with `contents: write` only there. Verify: the YAML parses; the publish job is the only one with write access.
- [ ] 1.3 Verify on this pull request: `build` runs by itself and uploads four artifacts; the team `.exe` prints usage.

## 2. Docs and check
- [x] 2.1 README line about downloads mentions both programs and where the build artifacts are. Verify: names match the spec.
- [x] 2.2 `openspec validate add-team-binaries` passes.
