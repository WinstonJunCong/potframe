# Design

## Context

Second learning project; follows `add-potframe-hash`. The plan names `tokio::process` and reading Blender's log line by line, following Tokio's own tutorial. Requirements: `specs/blender-render/spec.md`.

## Goals / Non-Goals

**Goals:** a library function `render_frame` that is testable without Blender; a thin `main`.

**Non-Goals:** frame ranges, other formats, cancelling, timeouts, parsing progress into numbers, scene settings, GPU choice.

## Decisions

- **Blender arguments:** `blender -b <file> -o <out>/frame_#### -F PNG -x 1 -f <n>`. `-o` and `-F` must come before `-f`, because Blender runs arguments in order. `-x 1` appends the `.png` extension; `####` becomes the zero-padded frame number.
- **`tokio` with only `rt`, `macros`, `process`, `io-util`.** Async is what the plan wants to learn and what the worker will need to run Blender beside network tasks. Alternative: `std::process` with a thread, rejected for this project's purpose.
- **Stream stdout, let stderr pass through to the terminal.** Blender prints progress on stdout. Simplest way to avoid the pipe-fills-up deadlock on the other stream.
- **Verify by exit status plus output file.** Blender can exit 0 without writing a frame, and exit status alone has hidden that before.
- **Blender path from `BLENDER` env var**, default `blender`. Needed for tests (a stand-in script) and for Windows/macOS install paths. No CLI flag.
- **Tests use a stand-in shell script** that mimics Blender's arguments and output (Unix only). The real Blender is checked by hand; CI would need an install.
- **Errors:** `Result<_, String>` as in `potframe-hash`.

## Risks / Trade-offs

- [Blender output format changes between versions] → only the `Fra:` prefix and the `-o` pattern are relied on; verified by a real render on Blender 4.0.
- [Stand-in script drifts from real Blender] → manual real render recorded in the task list.
