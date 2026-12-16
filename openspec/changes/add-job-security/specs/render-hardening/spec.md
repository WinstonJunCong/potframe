## ADDED Requirements

### Requirement: Blender runs in a sandbox (planned, after v1)
Where the worker PC's system supports it, Blender SHALL run in a sandbox that blocks all network access and allows access only to the job's own folder (read and write) and to the files Blender needs to run (read only). Where a system has no supported sandbox, the app and its documentation SHALL say plainly that scenes run unsandboxed there.

#### Scenario: Network blocked
- **WHEN** a program inside the sandbox tries to open a network connection
- **THEN** the attempt fails

#### Scenario: Files outside the job folder
- **WHEN** a program inside the sandbox tries to read or write a file outside the job folder and Blender's own files
- **THEN** the attempt fails

### Requirement: The owner decides what happens without a sandbox (planned, after v1)
If the sandbox cannot be started on a system that supports it, the worker SHALL NOT start Blender unless its owner has chosen to allow running without a sandbox. That choice SHALL be off by default and changeable at any time. While it is on, the app SHALL show a notice that scenes run unsandboxed on this PC.

#### Scenario: Sandbox unavailable, owner has not allowed it
- **WHEN** the sandbox cannot be started on a system that supports it and the owner has not allowed running without it
- **THEN** Blender is not started, the job is handed to another worker, and the owner sees the reason and where to change the choice

#### Scenario: Sandbox unavailable, owner has allowed it
- **WHEN** the sandbox cannot be started and the owner has allowed running without it
- **THEN** Blender starts without a sandbox and the unsandboxed notice stays visible

### Requirement: Embedded scripts are listed for the worker's owner (planned, after v1)
Before rendering a job, the worker SHALL list the Python scripts embedded in its scene file (text blocks, and driver expressions that need Python) and show the list to its owner together with the sender's name. Listing SHALL NOT run any of the scripts. A job whose scene has no embedded scripts SHALL need no prompt. The owner SHALL be able to decline a job, and the frames are then handed to other workers.

#### Scenario: Scene with a script
- **WHEN** a job's scene contains a text block and a driver script, from a sender the owner has not trusted
- **THEN** the owner sees both listed with the sender's name before any frame renders

#### Scenario: Listing does not execute
- **WHEN** the scene is listed
- **THEN** none of its scripts run

#### Scenario: Owner declines
- **WHEN** the owner declines a job with scripts
- **THEN** no frame of that job renders on this PC

### Requirement: Owners can trust a sender's scripts (planned, after v1)
The owner SHALL be able to choose "allow all and trust" for a sender. Jobs from a trusted sender SHALL render without a prompt, with their script lists still viewable in the job's details. The owner SHALL be able to withdraw that trust at any time, and removal of the sender from the team SHALL end it.

#### Scenario: Trusted sender
- **WHEN** the owner has chosen "allow all and trust" for a sender and that sender's job has scripts
- **THEN** the job renders without a prompt and the script list is available in the job's details

#### Scenario: Trust ends
- **WHEN** the owner withdraws trust, or the sender is removed from the team
- **THEN** the next job from that sender prompts again, or is refused

### Requirement: Optional limited worker account (planned, after v1)
The installer MAY offer to create a limited local account under which the worker runs Blender, asking for administrator approval once. PotFrame SHALL install and run without this account, in which case Blender runs under the owner's own account.

#### Scenario: Installed with the account
- **WHEN** the owner accepts the offer and approves the administrator prompt
- **THEN** Blender processes run under the limited account

#### Scenario: Installed without the account
- **WHEN** the owner declines the offer
- **THEN** installation completes, the worker runs, and no administrator approval was needed
