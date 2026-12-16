## ADDED Requirements

### Requirement: Blender runs in a sandbox (planned, after v1)
Where the worker PC's system supports it, Blender SHALL run in a sandbox that blocks all network access and allows access only to the job's own folder (read and write) and to the files Blender needs to run (read only). If the sandbox cannot be started, the worker SHALL NOT start Blender and SHALL tell its owner why. Where a system has no supported sandbox, the app and its documentation SHALL say plainly that scenes run unsandboxed there.

#### Scenario: Network blocked
- **WHEN** a program inside the sandbox tries to open a network connection
- **THEN** the attempt fails

#### Scenario: Files outside the job folder
- **WHEN** a program inside the sandbox tries to read or write a file outside the job folder and Blender's own files
- **THEN** the attempt fails

#### Scenario: Sandbox unavailable
- **WHEN** the sandbox cannot be started on a system that supports it
- **THEN** Blender is not started, the job is handed to another worker, and the owner sees the reason

### Requirement: Embedded scripts are listed for the worker's owner (planned, after v1)
Before rendering a job, the worker SHALL list the Python scripts embedded in its scene file (text blocks, and driver expressions that need Python) and show the list to its owner together with the sender's name. Listing SHALL NOT run any of the scripts. A job whose scene has no embedded scripts SHALL need no prompt. The owner SHALL be able to decline a job, and the frames are then handed to other workers.

#### Scenario: Scene with a script
- **WHEN** a job's scene contains a text block and a driver script
- **THEN** the owner sees both listed with the sender's name before any frame renders

#### Scenario: Listing does not execute
- **WHEN** the scene is listed
- **THEN** none of its scripts run

#### Scenario: Owner declines
- **WHEN** the owner declines a job with scripts
- **THEN** no frame of that job renders on this PC
