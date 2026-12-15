# Proposal

## Why

PotFrame workers fetch scene files from the job owner over Iroh (architecture plan, "Learning path before phase 1", mini project 3). Before building the farm on Iroh, we must prove from Rust that one PC can hand a file to another by a short ticket, with BLAKE3 verification, and learn the iroh and iroh-blobs APIs while they are still young (iroh-blobs is 0.x).

## What Changes

- Add a Rust command-line program `potframe-send` in `potframe-send/` with two commands: `send <file>` prints a ticket and serves the file; `receive <ticket> <dest>` fetches it and writes `dest`.
- No job, manifest or Blender logic. One file, one receiver at a time (more can connect).

## Capabilities

### New Capabilities
- `file-transfer`: Send one file from one PC to another using a ticket, with content verification.

### Modified Capabilities

## Impact

- New code: `potframe-send/` (Cargo package).
- New dependencies: `iroh`, `iroh-blobs`, `tokio`.
- The sender and receiver need to reach each other over UDP; across different networks they also need the n0 relay service (not verified in this change's tests, see design).
