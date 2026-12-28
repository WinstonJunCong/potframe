# Design

## Decisions

- **One shared version (decided by the owner).** The four programs are released together under one tag, as `release.yml` already does. The tag version is read from `potframe-team/Cargo.toml`, and the workflow fails (no tag) if another `potframe-*/Cargo.toml` has a different `version`. `--locked` builds need the version in each `Cargo.lock` to match, so a bump touches those too.
- **Tag when it does not exist.** The rule is "tag `v<version>` is missing", not a diff of the version between commits. It gives the same result for a normal bump, survives a squash merge or a merge of several commits, and does nothing on every later push to `main` because the tag then exists.
- **Starting the release (decided by the owner).** A tag pushed with the built-in `GITHUB_TOKEN` does not start other workflows, so `release.yml` would never run on it. After pushing the tag, `auto-tag.yml` runs `gh workflow run release.yml --ref v<version>`. `release.yml` gets a `workflow_dispatch` trigger for this; `GITHUB_REF_NAME` is the tag name in that run, so the publish step is unchanged. No token or secret is stored. A tag pushed by hand still starts `release.yml` through its tag trigger.
- **Permissions.** `auto-tag.yml` has `contents: write` and `actions: write`, and only that job. Nothing in it runs code from the pull request: it reads the version with `grep`/`sed` from files already on `main`.
- **Not a version policy.** The workflow does not decide the number. Someone chooses it in the pull request.

## Open points / shortcuts

- `shortcut: the version is read from the first version line of each Cargo.toml (the package one); if a manifest ever gets a workspace or a second version line, switch to cargo metadata.`
- `shortcut: if a tag is deleted and the version stays, the next push to main tags it again; that is intended, not guarded.`
- The workflow cannot be tried before it is on `main`. It is checked by reading it, by running its version-reading shell on the repository, and by the first real bump.
