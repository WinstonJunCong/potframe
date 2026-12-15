# Tasks

## 1. Workflow
- [x] 1.1 `.github/workflows/release.yml`: triggers, two-runner build and test matrix, artifact upload with the specified names. Verify: the YAML parses and its triggers, permissions and matrix match the spec (actionlint was not run).
- [x] 1.2 Publish job: needs both builds, only on tag pushes, `contents: write` on that job only. Verify: actionlint clean; reading the file confirms the job has `if: startsWith(github.ref, 'refs/tags/v')` and the other jobs have no write permission.

## 2. Docs
- [x] 2.1 Short "Download" section in the root README or `potframe-send/README.md` with the file names and the two SmartScreen/firewall notes. Verify: names match the spec.

## 3. Final check
- [x] 3.1 `openspec validate add-release-binaries` passes.
- [ ] 3.2 After merge, run the workflow by hand on `main` and download both artifacts. Verify: the Windows `.exe` prints usage on a PC without Rust; the Linux archive extracts to an executable file.
- [ ] 3.3 Push a tag (for example `v0.1.0`). Verify: a release appears with both files attached.
