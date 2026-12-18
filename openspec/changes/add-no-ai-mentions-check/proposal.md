# Proposal

## Why

Commits and pull requests in this repository must not carry AI tool mentions: no co-author lines naming a tool, no "generated with" footers. It has slipped through more than once because it relies on remembering. A check makes it automatic.

## What Changes

- A small workflow runs on every pull request and fails if the pull request title, description or any commit message in it mentions an AI tool by name, or contains a co-author line.
- It is a separate workflow, so the required build checks stay as they are. The owner can add it to the repository ruleset later.

## Capabilities

### New Capabilities
- `repo-hygiene`: automatic checks on what pull requests and commits may say.

### Modified Capabilities

## Impact

- New file: `.github/workflows/no-ai-mentions.yml`. Read-only access, no secrets.
- It does not scan repository files, only the text people see in the pull request and its history.
