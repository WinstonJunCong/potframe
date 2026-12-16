# Tasks

## 1. Project setup
- [x] 1.1 `potframe-send` package with `iroh`, `iroh-blobs`, `tokio`. Verify: `cargo build`.

## 2. Send and receive
- [x] 2.1 `send`: validate the file, import it, print the ticket, serve until Ctrl-C. Verify: integration test reads one ticket line from stdout; test for a missing path.
- [x] 2.2 `receive`: parse the ticket first, connect with the ticket's full address, fetch, export, print the hash. Verify: integration test moves 1 MiB between two processes, bytes equal, printed hash equals `blake3::hash`, existing dest replaced.
- [x] 2.3 Argument errors. Verify: tests for wrong arguments (status 2) and invalid ticket (status 1, no file).

## 3. Docs
- [x] 3.1 `potframe-send/README.md` with the two-PC steps. Verify: the commands in it match the real CLI.

## 4. Final check
- [x] 4.1 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test`, `openspec validate add-potframe-send` clean.
- [x] 4.2 Manual: send a file between two different PCs on the same home network, then (optional) across networks. Record the result in the PR. Result (reported by the owner): Windows sender running the release `.exe`, Linux receiver, SHA-256 of both files matched, 216,660 bytes.
