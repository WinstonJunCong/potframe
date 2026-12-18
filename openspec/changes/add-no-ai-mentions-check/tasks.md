# Tasks

## 1. Workflow
- [x] 1.1 `.github/workflows/no-ai-mentions.yml` with the triggers and the match rules in the design. Verify: the script run locally against a clean text and against a title, a body and a commit message that each contain a match; each case reports the right place.

## 2. Final check
- [x] 2.1 `openspec validate add-no-ai-mentions-check` passes.
- [ ] 2.2 On this pull request: the check runs; a description with a footer fails it and removing the footer passes it. Verify in the Actions tab.
