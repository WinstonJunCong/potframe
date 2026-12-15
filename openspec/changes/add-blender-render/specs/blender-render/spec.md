## ADDED Requirements

### Requirement: Render one frame
Given a `.blend` file, a frame number and an output folder, the tool SHALL run Blender in background (no window) to render that single frame as a PNG named `frame_<number padded to 4 digits>.png` in the output folder, and on success print that file's path to standard output.

#### Scenario: Successful render
- **WHEN** Blender renders frame 7 of `shot.blend` into `out/`
- **THEN** `out/frame_0007.png` exists and its path is printed on the last line of standard output
- **AND** the exit status is success

### Requirement: Blender program is configurable
The tool SHALL run the program named by the `BLENDER` environment variable, or `blender` from the search path when it is not set.

#### Scenario: BLENDER set
- **WHEN** `BLENDER=/opt/blender/blender` is set
- **THEN** that program is the one started

### Requirement: Progress is shown live
The tool SHALL print each line Blender writes to standard output that starts with `Fra:` as soon as it is produced, before Blender exits.

#### Scenario: Progress line
- **WHEN** Blender prints `Fra:7 Mem:12M | Time:00:01.2 | Remaining:00:03`
- **THEN** that line appears on the tool's standard error while Blender is still running

### Requirement: Success means a real frame
The tool SHALL treat the render as failed unless Blender exits with status 0 AND the expected PNG exists and is not empty.

#### Scenario: Blender fails
- **WHEN** Blender exits with a non-zero status
- **THEN** the tool prints an error mentioning the status to standard error and exits non-zero

#### Scenario: Blender exits cleanly but writes nothing
- **WHEN** Blender exits with status 0 but the expected PNG is missing or empty
- **THEN** the tool prints an error naming the expected file and exits non-zero

#### Scenario: Blender cannot be started
- **WHEN** the Blender program is not found
- **THEN** the tool prints an error naming the program and exits non-zero

### Requirement: Clear failure on bad input
The tool SHALL print a usage message to standard error and exit non-zero when it is not given exactly a `.blend` path, a frame number and an output folder, or when the frame is not a non-negative whole number or the `.blend` file does not exist.

#### Scenario: Wrong arguments
- **WHEN** fewer or more than three arguments are given, or the frame is `abc`
- **THEN** a usage message is printed and the exit status is non-zero

#### Scenario: Missing .blend
- **WHEN** the `.blend` path does not exist
- **THEN** an error naming it is printed and Blender is not started
