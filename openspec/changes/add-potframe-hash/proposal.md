# Proposal

## Why

PotFrame workers must know which files a job needs and whether they already hold them. The architecture plan (Team render farm: architecture plan, "Learning path before phase 1") makes a content hash per file the foundation of the package manifest and the content-addressed cache. `potframe-hash` is mini project 1: the smallest real piece of that, and the vehicle for learning Cargo, crates, structs, `Result` and serde before any networking.

## What Changes

- Add a new Rust command-line program, `potframe-hash`, in the `potframe-hash/` directory.
- It walks a folder, computes a BLAKE3 content hash of every file, and prints the results as JSON.
- No networking, no Blender, no manifest format yet. The output shape is chosen so it can grow into the manifest builder.

## Capabilities

### New Capabilities
- `folder-hashing`: Walk a folder and report a content hash (and size) for every file in it, as deterministic JSON.

### Modified Capabilities
<!-- none: this is the first capability in the repo -->

## Impact

- New code: `potframe-hash/` (Cargo package).
- New dependencies: `blake3`, `serde` (with `derive`), `serde_json`.
- No existing code or specs are affected.
