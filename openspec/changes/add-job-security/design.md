# Design

## Context

Requirements are in `specs/job-security/spec.md` (v1) and `specs/render-hardening/spec.md` (planned after v1). The architecture plan's row "A .blend can run code" names the mitigations; the row "Different GPUs" describes the test-frame check; the row "Invite code leaks" gives invite expiry, per-PC keys and member removal. The worker does not exist yet, so this change fixes behaviour only.

Product framing, as the owner puts it: "imitate what a aws deadline can do but on lite mode". That is a small, trust-based farm for a handful of artists, not a managed cloud service, which is why identity is invite-based and there is no central server to administer.

## Goals / Non-Goals

**Goals:** a worker never runs Python from a scene it received; it knows who sent each job; silent wrong renders are surfaced.

**Non-Goals:** the signing scheme, the invite format, the sandbox technology and the worker's user interface. They belong to later changes. Also out of scope: protecting against a team member who is trusted but malicious in ways other than scripts.

## Evidence: what Blender does (4.0.2, Linux, tested)

Blender's own `--help` calls `-Y / --disable-autoexec` "(pydrivers & startup scripts), (default)" and `-y / --enable-autoexec` its opposite. A test scene with a startup text block and a Python driver, headless:

| Launch | Startup script | Python driver |
|---|---|---|
| factory preferences, no flag | blocked | blocked |
| `--enable-autoexec` | **ran** | **ran** |
| preferences saved with auto-run **on**, no flag | **ran** | **ran** |
| preferences with auto-run on, `--disable-autoexec` before the file | blocked | blocked |
| preferences with auto-run on, `--disable-autoexec` after the file | blocked | blocked |

So the default is safe only until a user's preferences say otherwise, and the explicit flag overrides those preferences. The flag worked after the file name too in 4.0.2, but the spec puts it first because later versions may change option order handling.

Drivers, with the flag on: `frame*0.1` is still evaluated (simple expressions do not need Python). `__import__('math').sqrt(frame)*10` is not: it evaluates to 0, and the log has `BPY_driver_exec: restricted access disallows name '__import__', enable auto-execution to support`. At frame 16 the object's Y position was 0 instead of 40, with no error and a normal exit status.

Reproduce: make a scene with a text block (Register on) and a driver using a Python call, then run `blender -b [flag] scene.blend -f 1` with and without the flag and with a preferences file that enables auto-run (point `BLENDER_USER_CONFIG` at a scratch folder). The Blender manual was not consulted; these results come from `--help` and the experiments above, and must be rerun for each Blender version PotFrame supports.

## Decisions

- **The flag is not configurable.** The farm's whole value is that a teammate's PC opens files from others. A setting that enables auto-run would be turned on once "to make this scene work" and forgotten. A scene that needs scripts is fixed on the artist's side (bake the driver, replace it with a simple expression).
- **Blocked scripts warn, they do not fail the job.** Failing would reject many ordinary scenes; staying silent gives wrong frames. The plan's test-frame check compares worker against worker, and every worker blocks the same script, so the frames agree with each other and still differ from the artist's view. The log warning is therefore the only automatic signal, and the submitter's own look at the test frames (already part of the plan) is the check. Alternative: fail by default with an opt-out, rejected as too noisy for v1.
- **Identity is the PC's own key** (each PC already has one, as the plan says), and a job's signature uses it. Which signature scheme and whether the connection's own authentication is enough on its own is left to the implementing change; the spec only requires that a stored or forwarded job can still be verified.
- **Signature covers the file-list hash.** Files then cannot be swapped after signing, because file contents are verified against their hashes when transferred.
- **A worker serves files only to team members**, and refuses requests from PCs no longer in the team, even when a ticket is valid, so a ticket is not a bearer key. Decided: yes. Whether the file-transfer library lets the provider see and refuse the requester is not checked yet, and is the next technical check (a small spike).
- **Owner override instead of failing closed.** When a sandbox cannot start, the default is to not run Blender, but the worker's owner can choose to allow running without it, with a notice that stays visible. Alternative: always fail closed, rejected because a PC with a broken sandbox would then be useless and owners would look for worse workarounds.
- **Refusing scenes with blocked scripts is an opt-in setting owned by each worker's owner; the default stays warn.** A worker with it on stops before real frames start and tells the submitter which script and which worker, so the submitter troubleshoots their own scene, which is where the fix belongs. Alternatives: a team-wide or per-job setting, rejected because the owner of a PC decides what runs on it, and a per-job flag would let the sender override the owner. Consequence: a job is not failed as a whole; workers with the setting off keep rendering it.
- **"Allow all and trust" per sender for the script listing,** so an owner is not asked on every job from a teammate they trust. Trust ends when the owner withdraws it or the sender leaves the team.
- **The limited worker account is optional and after v1.** The installer would create it with one administrator prompt, and PotFrame must install and run without it.
- **Sandbox and script listing are specified now, built later.** They are the second line of defence: auto-run off stops scripts, but a bug in Blender's file parser could still be triggered by a crafted file, and only a sandbox limits that. The listing is informational while auto-run is off; its main use is explaining blocked-script warnings and letting an owner refuse a sender's file.

## Adjacent risks noted, not specified here

- File paths inside a job's file list that are absolute or contain `..` could write outside the job folder when a worker unpacks it.
- Scenes can reference files anywhere (linked libraries, textures, caches); a path outside the job folder reads a local file into the render.
- Shader scripts (OSL) and Blender add-ons installed on the worker's own PC run code that auto-run does not cover.
- A crafted file may exploit a Blender bug before any script setting matters (the case for the sandbox).
- A job can ask for huge resolutions or sample counts to hog a PC.
- The plan's limited worker account (the worker under its own low-rights user) is not in the user's v1 list; see open questions.

## Risks / Trade-offs

- [Scenes using script drivers render differently or look wrong] → blocked-script warning plus the submitter's look at test frames; artists bake or simplify drivers.
- [Log text for blocked scripts changes between Blender versions] → rerun the evidence table when supporting a new version; keep the matching in one place.
- [Teams on Windows get no sandbox at first] → say so in the app and docs; the v1 layers still apply.
- [Removing a member cancels their running jobs, which may surprise them] → show the reason in the job's status.

## Open Questions

- **Windows sandbox (research item):** which approach (restricted token or AppContainer, a low-rights local account, or Windows Sandbox)? Not researched yet. Until it is, Windows workers run unsandboxed and say so.
- **Provider-side membership check (next technical check):** does the file-transfer library let the provider see who is asking and refuse? A small spike answers this; the requirement stands either way.
