## ADDED Requirements

### Requirement: Send a file and print a ticket
`send <file>` SHALL make the file available to other PCs and print a ticket, alone on one line, to standard output. Instructions for the user SHALL go to standard error. The tool SHALL keep serving until it is interrupted (Ctrl-C), then exit with success.

#### Scenario: Ticket printed
- **WHEN** `send photo.exr` is run on an existing file
- **THEN** exactly one line, the ticket, appears on standard output
- **AND** the program keeps running

#### Scenario: Not a file
- **WHEN** the path does not exist or is a folder
- **THEN** an error naming the path is printed to standard error, nothing is printed to standard output and the exit status is non-zero

### Requirement: Receive a file by ticket
`receive <ticket> <dest>` SHALL fetch the file the ticket refers to from the sender and write it to `dest`, replacing `dest` if it exists. On success it SHALL print the file's BLAKE3 hash (64 lowercase hex characters, the same hash `potframe-hash` reports) to standard output and exit with success.

#### Scenario: Byte-identical copy
- **WHEN** a sender is serving a file and `receive` is run with its ticket
- **THEN** `dest` has exactly the sender's bytes
- **AND** the printed hash equals the BLAKE3 hash of those bytes

#### Scenario: Destination exists
- **WHEN** `dest` already exists
- **THEN** it is replaced by the received file

### Requirement: Content is verified
The transfer SHALL verify the data against the hash in the ticket as it arrives, and SHALL NOT leave a `dest` file whose content does not match that hash.

#### Scenario: Wrong or corrupted data
- **WHEN** the sender cannot provide bytes matching the ticket's hash
- **THEN** the receive fails with an error and `dest` is not written

### Requirement: Works without internet services on a direct connection
The ticket SHALL carry the sender's direct network addresses, so a receiver that can reach the sender over the network can fetch the file without any external lookup service.

#### Scenario: Offline, same machine or LAN
- **WHEN** neither process can reach the internet and the receiver can reach the sender's address
- **THEN** the transfer succeeds

### Requirement: Clear failure on bad input
The tool SHALL print a usage message to standard error and exit with status 2 for unknown commands or the wrong number of arguments. It SHALL print an error to standard error and exit with status 1, writing no file, for a ticket that cannot be parsed.

#### Scenario: Wrong arguments
- **WHEN** `receive` is run with only one argument
- **THEN** a usage message is printed and the exit status is 2

#### Scenario: Invalid ticket
- **WHEN** `receive not-a-ticket out.bin` is run
- **THEN** an error is printed, `out.bin` is not created and the exit status is 1
