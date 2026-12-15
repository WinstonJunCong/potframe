# potframe-send

Copies one file from one PC to another with [Iroh](https://www.iroh.computer/),
using a ticket. Mini project 3 of the PotFrame learning path.

On the PC that has the file:

```
cargo run --release -- send scene.blend
# stdout: the ticket (one long line starting with "blob")
# keeps running; Ctrl-C to stop
```

On the other PC (any network; same ticket):

```
cargo run --release -- receive <ticket> scene.blend
# stdout: the file's BLAKE3 hash, same as potframe-hash prints
```

- Data is checked against the hash in the ticket as it arrives.
- An existing destination file is replaced.
- Anyone with the ticket can fetch the file while the sender runs.
- Known limits (marked `shortcut:` in the code): the file is held in RAM on both
  sides; a receiver waits forever if the sender is gone.
- Tests move a file between two processes on one machine. Two different PCs,
  and the relay path across networks, have to be tried by hand.

Behaviour: `openspec/changes/add-potframe-send/specs/file-transfer/spec.md`.
