# Tasks

## 1. Workflow
- [x] 1.1 `auto-tag.yml`: on push to `main` for the `Cargo.toml` files, read the shared version, fail if the four differ, tag if missing, start `release.yml`. Verify: the shell that reads and compares the versions run on the repository (same, then one changed, then a tag that exists); the YAML read through (actionlint not run).
- [x] 1.2 `release.yml`: add `workflow_dispatch`, and publish only when the ref is a tag. Verify: the publish step still uses the tag name from `GITHUB_REF_NAME`.

## 2. Version
- [x] 2.1 Set all four `Cargo.toml` and `Cargo.lock` entries to 0.3.0. Verify: `cargo build --locked` for `potframe-team` and `potframe-send`.

## 3. Docs and check
- [x] 3.1 README: how a release is made (bump the version in a pull request, merge, the tag and release follow). Verify: matches the workflow.
- [ ] 3.2 `openspec validate add-auto-tag` passes.
- [ ] 3.3 After merge: `v0.3.0` exists and the release has four files. Record the result in the pull request.
