## ADDED Requirements

### Requirement: Hash every file in a folder
The tool SHALL, given a folder path, report a content hash for every regular file found in that folder and all of its subfolders.

#### Scenario: Nested files are all reported
- **WHEN** the folder contains `a.txt` and `sub/b.txt`
- **THEN** the output contains exactly two entries, one for `a.txt` and one for `sub/b.txt`

#### Scenario: Empty folder
- **WHEN** the folder contains no files
- **THEN** the output is an empty list and the exit status is success

### Requirement: Hash depends only on file content
The hash of a file SHALL be the BLAKE3 hash of its bytes, written as 64 lowercase hexadecimal characters. It SHALL NOT depend on the file's name, location or timestamps.

#### Scenario: Same bytes, different names
- **WHEN** two files in different folders have identical bytes but different names
- **THEN** both entries have the same hash

#### Scenario: One byte changes
- **WHEN** a single byte of a file is changed
- **THEN** that file's hash changes

#### Scenario: Known value
- **WHEN** a file is empty
- **THEN** its hash is `af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262`

### Requirement: JSON output
The tool SHALL print a single JSON array to standard output. Each element SHALL be an object with `path` (the file's path relative to the given folder, using `/` as separator on every platform), `hash` (as above) and `size` (the file length in bytes).

#### Scenario: Entry shape
- **WHEN** the folder contains `sub/b.txt` holding 5 bytes
- **THEN** the output contains `{"path":"sub/b.txt","hash":"<64 hex chars>","size":5}` as one element (whitespace may vary)

### Requirement: Deterministic output
The tool SHALL list entries sorted by `path` in ascending byte order, so that the same folder contents always produce identical output.

#### Scenario: Repeated runs
- **WHEN** the tool is run twice on an unchanged folder
- **THEN** both outputs are byte-for-byte identical

### Requirement: Symbolic links are not followed
The tool SHALL NOT follow symbolic links and SHALL NOT report them as files.

#### Scenario: Symlink present
- **WHEN** the folder contains a symbolic link to a file or folder
- **THEN** the link produces no entry and the run still succeeds

### Requirement: Clear failure on bad input
The tool SHALL exit with a non-zero status and print a human-readable message to standard error, and SHALL print nothing to standard output, when it cannot complete.

#### Scenario: Missing argument
- **WHEN** no folder argument is given
- **THEN** a usage message is printed to standard error and the exit status is non-zero

#### Scenario: Folder does not exist or is a file
- **WHEN** the given path does not exist or is not a folder
- **THEN** an error naming that path is printed to standard error and the exit status is non-zero

#### Scenario: Unreadable file
- **WHEN** a file in the folder cannot be read
- **THEN** an error naming that file is printed to standard error, the exit status is non-zero, and no partial JSON is printed
