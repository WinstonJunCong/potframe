# Design

## Context

Third learning project, after `add-potframe-hash` and `add-blender-render`. Versions checked 14 Dec 2026: iroh 1.7.0, iroh-blobs 0.105.0 (the crate's README says it is not yet production quality). The crate's own `examples/transfer.rs` is the starting point. Requirements: `specs/file-transfer/spec.md`.

## Goals / Non-Goals

**Goals:** a send/receive pair small enough to read in one sitting; a test that moves real bytes between two processes.

**Non-Goals:** folders, progress bars, resuming across runs, multiple files, a persistent store, authentication or access control beyond "whoever has the ticket", timeouts.

## Decisions

- **Two commands in one binary, arguments by `std::env::args` slice-matching**, as in `potframe-render`. `clap` arrives with the real `potframe` CLI.
- **Connect with the full address from the ticket**, then `store.remote().fetch(connection, hash)`. The crate's example passes only the sender's id to a `Downloader`, which then needs n0's discovery servers to find the sender. Measured: with the example's approach a local transfer failed; with the full address it works offline. Alternative: the `Downloader`, rejected for that reason; it is the better fit later for many providers.
- **Endpoint preset `presets::N0`**, the default with n0's relay and discovery, so transfers across different home networks can work. Alternative: `Minimal`, rejected because it would silently make cross-network transfers impossible.
- **`MemStore`.** `shortcut: the whole file is held in RAM on both sides, switch to FsStore (iroh-blobs fs-store) before sending real scene files.`
- **No connect timeout.** `shortcut: if the sender is gone the receiver waits until Ctrl-C, add a timeout when the farm needs to report failures.`
- **Ticket on stdout, everything else on stderr**, so scripts and the test can capture the ticket.
- **Errors: `Box<dyn Error>`** returned from `main`, which prints `Error: ...` and exits 1. Many different library error types; `?` converts them all.
- **Tests run the real binary** (a sender process and a receiver process) on one machine.

## Risks / Trade-offs

- [Tests prove only a same-machine transfer; the plan's "two PCs at home" check, and the relay path across networks, are not covered] → README gives the two-PC steps; record the result in this change's task 4.2 when run by hand.
- [With internet access the test processes also contact n0 services] → harmless; they are not needed for the transfer.
- [iroh-blobs 0.x API changes] → versions pinned by `Cargo.lock`; read the changelog when upgrading.

## Open Questions

- Does the relay path work from the user's home network? Answered by the manual two-PC test.
