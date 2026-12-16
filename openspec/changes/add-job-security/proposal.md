# Proposal

## Why

A `.blend` file can carry Python: startup scripts in text blocks, and drivers whose expressions call Python functions. A teammate's worker PC will open files sent by other people, so a careless or malicious file could run code with that person's rights. The architecture plan lists this risk ("A .blend can run code") with four mitigations: invite-only peers, jobs signed by the sender's key, Blender run with `--disable-autoexec`, and a limited worker account. This change turns those into testable requirements before any worker code exists.

## What Changes

- Specify the v1 protections: Blender always starts with auto-run off, job data can never add Blender options or code, blocked scripts are reported instead of silently changing the render, only invited team members can send jobs, every job is signed, and tickets stay inside the team.
- Specify, as planned for after v1: a sandbox around Blender (the owner can allow running without it), a pre-render listing of embedded scripts shown to the worker's owner with per-sender trust, and an optional limited worker account.
- No code. No change to the existing programs.

## Capabilities

### New Capabilities
- `job-security`: What a worker requires before it opens a scene (v1): auto-run off, no injected options, blocked-script warnings, team membership, signed jobs, tickets kept in the team.
- `render-hardening`: Planned after v1: a sandboxed Blender process, a script listing for the worker's owner, and an optional limited worker account.

### Modified Capabilities

## Impact

- New specs only. The future worker (`potframe`) and the Blender add-on must satisfy them.
- Related plan sections: "A .blend can run code", "Invite code leaks", "Different GPUs" (the test-frame check).
- `potframe-send` is a learning tool and is not changed; its tickets are printed on screen by design.
