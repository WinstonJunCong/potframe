# Proposal

## Why

Workers in PotFrame render by running Blender in the background (architecture plan, "Learning path before phase 1", mini project 2). Before any networking, we need to prove from Rust that we can start Blender, watch its progress, and know whether a frame really rendered.

## What Changes

- Add a Rust command-line program `potframe-render` in `potframe-render/`.
- It runs Blender headless on a `.blend` file, renders one frame, prints Blender's progress lines as they arrive, and checks the frame was produced.

## Capabilities

### New Capabilities
- `blender-render`: Render one frame of a `.blend` file with headless Blender and verify the result.

### Modified Capabilities

## Impact

- New code: `potframe-render/` (Cargo package).
- New dependency: `tokio` (the plan's async runtime; this project is where it is learned).
- Needs Blender installed to run for real. Tests use a stand-in program.
