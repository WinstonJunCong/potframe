## ADDED Requirements

### Requirement: Blender runs with auto-run disabled
The worker SHALL start every Blender process with automatic Python execution disabled, using the `--disable-autoexec` option placed before the scene file on the command line, whatever the worker PC's own Blender preferences say. PotFrame SHALL NOT provide any setting, job option or command-line flag that turns automatic execution on.

#### Scenario: Startup script in the scene
- **WHEN** a scene contains a text block marked to run on load, and the worker PC's Blender preferences allow auto-run
- **THEN** the script does not run

#### Scenario: Python driver in the scene
- **WHEN** a scene contains a driver whose expression calls Python functions
- **THEN** the expression is not executed by Python

#### Scenario: No way to enable it
- **WHEN** a user or a job asks for auto-run to be enabled
- **THEN** there is no such option, and Blender is still started with auto-run disabled

### Requirement: Job data cannot add options or code
The worker SHALL build the Blender command line itself from fixed parts. No field of a job (names, paths, settings) SHALL be passed to Blender as an option, a Python expression or a script, and a file name that looks like an option SHALL NOT be read as one.

#### Scenario: Option-like file name
- **WHEN** a scene or a file in the job is named like a Blender option, for example `--python-expr`
- **THEN** it is treated as a file name only, and no option is applied

### Requirement: Blocked scripts are reported
When Blender's log shows that a script was blocked, the worker SHALL record a warning for the job that names the kind of script and says the result may differ from what the artist sees. The warning SHALL be shown to the submitter before the real frames start, together with the test frames. Blocking a script SHALL NOT by itself fail the job.

#### Scenario: Blocked driver
- **WHEN** a driver expression calling a Python function is blocked while the test frame renders
- **THEN** the submitter sees a warning naming the driver script, next to the test frames

#### Scenario: Simple driver expressions
- **WHEN** a driver uses a simple expression such as `frame * 0.1`
- **THEN** it works as normal and produces no warning

### Requirement: A worker's owner can refuse scenes with blocked scripts (opt-in)
Each worker SHALL have a setting, owned by that worker's owner and off by default, that makes the worker refuse a job when a script in its scene was blocked. The setting SHALL NOT be a team-wide or per-job setting. With the setting on, the worker SHALL stop work on that job before real frames start on this PC, and the submitter SHALL be told which script was blocked and which worker refused, so they can fix their own scene. Other workers, whose setting is off, SHALL continue the job and show the warning above. With the setting off, the worker continues with the warning only.

#### Scenario: Setting on
- **WHEN** a worker's owner has the setting on and a test frame shows a blocked driver script
- **THEN** that worker does not render the job's real frames, and the submitter sees the script's name and that this worker refused

#### Scenario: Setting off
- **WHEN** a worker's setting is off and a script is blocked
- **THEN** the worker continues with the warning only

#### Scenario: Workers differ
- **WHEN** one worker has the setting on and another has it off
- **THEN** the first refuses the job and the second renders it, and the submitter sees both outcomes

### Requirement: Only invited team members can send jobs
A worker SHALL accept jobs only from PCs that joined its team with a valid invite. Each PC SHALL have its own key. An invite code SHALL expire, and any team member SHALL be able to remove a PC from the team.

#### Scenario: Stranger
- **WHEN** a PC that never joined the team sends a job
- **THEN** the worker refuses it and does not download or open anything

#### Scenario: Expired invite
- **WHEN** someone tries to join with an expired invite code
- **THEN** the join fails and the PC is not added to the team

#### Scenario: Removed PC
- **WHEN** a PC has been removed from the team
- **THEN** its new jobs are refused, and its jobs still waiting or running are cancelled

### Requirement: Every job is signed
Every job SHALL carry a signature made with the sending PC's key over the whole job description, including the hash that identifies its file list. The worker SHALL verify the signature against the team's member list before it downloads any file or starts Blender, and SHALL tell its owner which team member sent each job it renders.

#### Scenario: Valid job
- **WHEN** a job is correctly signed by a current team member
- **THEN** the worker accepts it and shows its owner the sender's name

#### Scenario: No signature or wrong signer
- **WHEN** a job has no signature, or is signed by a key that is not a current team member
- **THEN** the worker refuses it with a message that names the reason

#### Scenario: Changed after signing
- **WHEN** any part of a signed job is altered, including the file list hash
- **THEN** verification fails and the job is refused

### Requirement: Tickets stay within the team
A ticket gives whoever holds it access to its file. The farm SHALL send tickets only to team members inside the team's own encrypted messages. It SHALL NOT put tickets in logs or screens that are visible to anyone outside the PC's owner, in invite codes, or in anything uploaded outside the team. A worker serving a file SHALL serve it only to current team members, even when the requester holds a valid ticket.

#### Scenario: Outsider with a ticket
- **WHEN** a PC outside the team presents a valid ticket for a file
- **THEN** the worker refuses to send the file

#### Scenario: Removed member with a ticket
- **WHEN** a PC that was removed from the team asks for a file with a ticket it received earlier
- **THEN** the worker refuses to send the file
