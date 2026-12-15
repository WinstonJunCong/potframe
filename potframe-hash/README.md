# potframe-hash

Walks a folder and prints a BLAKE3 content hash for every file, as JSON.
Mini project 1 of the PotFrame learning path; it grows into the manifest builder.

```
cargo run -- <folder>
```

Example (a folder with `a.txt` containing `hi` and an empty `sub/empty.bin`):

```
[
  {
    "path": "a.txt",
    "hash": "<64 hex characters>",
    "size": 2
  },
  {
    "path": "sub/empty.bin",
    "hash": "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
    "size": 0
  }
]
```

Entries are sorted by path, symlinks are skipped, and on any error nothing is
printed to stdout and the exit status is non-zero. Full behaviour:
`openspec/changes/add-potframe-hash/specs/folder-hashing/spec.md`.
