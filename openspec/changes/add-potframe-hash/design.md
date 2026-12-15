# Design

## Context

First Rust code in the repo, written by a Python-literate beginner as a guided learning exercise (see the architecture plan's learning path). The tool is small but is meant to grow into the manifest builder, so its pieces should be separable. Requirements are in `specs/folder-hashing/spec.md`.

## Goals / Non-Goals

**Goals:**
- A tiny, readable program that exercises Cargo, crates, structs, `Result`/`?`, iteration and serde.
- Logic in a library (`lib.rs`) with a thin `main.rs`, so it can be tested and later reused by the `potframe` program.

**Non-Goals:**
- Parallel hashing, progress output, ignore rules, caching, streaming JSON, a manifest format. These come later.

## Decisions

- **Location: `potframe-hash/` Cargo package, not a root package.** Mini projects 2 and 3 can sit beside it; they can be merged into a workspace when `potframe` is created. Alternative: root package, rejected as it would need restructuring in phase 1.
- **Hash with the `blake3` crate.** The plan mandates BLAKE3 (same as Iroh). Use `blake3::Hasher` with `update_reader`-style streaming so large `.blend` files are not loaded into memory.
- **Walk with `std::fs::read_dir` and a small recursive function**, using `symlink_metadata` to detect links. Alternative: the `walkdir` crate. Hand-rolling first teaches recursion, `Result` and `PathBuf`; `walkdir` can replace it later if wanted.
- **Arguments via `std::env::args`.** One positional argument needs no parser. `clap` arrives with the real `potframe` CLI.
- **Output via `serde` + `serde_json`.** A `FileEntry { path, hash, size }` struct derives `Serialize`. The same struct will later derive `Deserialize` for the manifest.
- **Errors: `Result<T, String>` with messages that name the path.** The simplest thing that shows `Result` and `?` without extra concepts. Alternatives: `Box<dyn Error>`, or `anyhow`/`thiserror`; adopt one when errors need to be inspected or combined (phase 1 `potframe`).
- **Collect everything, sort, then print once.** Guarantees determinism and the "no partial JSON on failure" requirement. Cost: all entries held in memory, fine at this scale.
- **Paths:** relative to the root, components joined with `/` regardless of OS.

## Risks / Trade-offs

- [Non-UTF-8 file names cannot become JSON strings] → report an error naming the file (lossy conversion would break the "path identifies file" contract).
- [Memory use for very large folders] → acceptable for now; revisit when the manifest is built.
