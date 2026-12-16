# Tasks

## 1. This change
- [x] 1.1 Specify the v1 layers in `specs/job-security/spec.md` and the planned layers in `specs/render-hardening/spec.md`. Verify: `openspec validate add-job-security` passes.
- [x] 1.2 Record the Blender 4.0.2 behaviour in `design.md` with the way to reproduce it. Verify: the table in the design matches a fresh run of the commands described there.
- [x] 1.3 The project owner reviews the open questions in `design.md` and decides which block v1. Verify: each question is answered in the design or moved to a later change. (Answered: sandbox override, opt-in hard fail, membership check, optional limited account, script trust. Hard-fail setting: owned by each worker's owner, off by default. Still open: Windows sandbox research, the spike.)

## Workflow follow-up

Each item is its own OpenSpec change, started when the worker exists. Not tracked here.

- Worker launch: command builder with the fixed option set, the auto-run flag, and the blocked-script log scan.
- Teams: invite codes, member list, removal, per-PC keys.
- Job signing and verification, including the provider-side membership check.
- Linux sandbox; Windows approach once decided.
- Script listing for the worker's owner, with per-sender trust.
- Spike: can the provider see and refuse the requester in the file-transfer library?
- Research: Windows sandbox options.
- Optional limited worker account in the installer.
