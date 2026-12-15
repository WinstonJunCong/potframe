# Tasks

## 1. Project setup
- [x] 1.1 `cargo new potframe-render`; add `tokio` (features `rt`, `macros`, `process`, `io-util`). Verify: `cargo build`.

## 2. Render a frame
- [x] 2.1 `render_frame` in `lib.rs`: start Blender, stream `Fra:` lines to stderr, wait, check status and PNG. Verify: tests with a stand-in script for success, non-zero exit, exit 0 with no file, empty file, program not found.
- [x] 2.2 Progress lines appear before exit. Verify: test where the stand-in prints a `Fra:` line then sleeps, captured via the callback/output order.

## 3. Command line
- [x] 3.1 `main.rs`: parse three arguments, check the `.blend` exists, call `render_frame`, print the path. Verify: integration tests for success, bad arguments, missing `.blend`.
- [x] 3.2 `potframe-render/README.md`. Verify: the documented command works with real Blender.

## 4. Final check
- [x] 4.1 Real render with Blender 4.0 of a generated `.blend`. Verify: PNG exists, tool prints its path.
- [x] 4.2 `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` clean; `openspec validate add-blender-render` passes.
