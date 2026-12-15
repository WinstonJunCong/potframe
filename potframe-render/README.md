# potframe-render

Renders one frame of a `.blend` file with headless Blender, shows Blender's
`Fra:` progress lines live, and checks that the PNG really exists.
Mini project 2 of the PotFrame learning path.

```
cargo run -- shot.blend 7 renders
# Fra:7 Mem:11.50M ... | Finished      (stderr)
# renders/frame_0007.png                (stdout)
```

- Blender is `blender` from your PATH, or the program in the `BLENDER` variable
  (e.g. `BLENDER="C:\Program Files\Blender Foundation\Blender 4.0\blender.exe"`).
- Exit status is non-zero, with a message on stderr, if Blender fails, cannot be
  started, or exits cleanly without writing the frame.
- Checked by hand against Blender 4.0.2 (Ubuntu build, which has no denoiser:
  turn denoising off in the scene there).

Behaviour: `openspec/changes/add-blender-render/specs/blender-render/spec.md`.
