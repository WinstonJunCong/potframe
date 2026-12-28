# PotFrame

A peer-to-peer render farm for small teams. A handful of trusted artists render each other's Blender frames on their own PCs, across different homes, with no server to run.

**Status: early development.** The farm itself does not exist yet. What is here are the first small building blocks, written one at a time while learning Rust. Nothing in this repository is ready for production work.

## The idea

- **Small and trusted:** built for 3 to 10 people who know each other.
- **No permanent server:** whoever submits a job coordinates that job; when nobody is rendering, nothing needs to run.
- **Owners stay in charge:** a PC renders only when its owner allows it.
- **One frame is one unit of work:** if a machine drops out, only its frame is handed to someone else.
- **Blender first**, other renderers later. Written in Rust, with [Iroh](https://www.iroh.computer/) for the peer-to-peer connections.

## What is here

Each folder is a separate small Rust program with its own README.

| Program | What it does |
|---|---|
| [`potframe-hash`](potframe-hash) | Prints a BLAKE3 content hash for every file in a folder, as JSON. |
| [`potframe-render`](potframe-render) | Renders one frame of a `.blend` file with headless Blender, shows progress and checks the frame was written. |
| [`potframe-send`](potframe-send) | Copies one file from one PC to another with a ticket, using Iroh. By default it uses Iroh's public relay and discovery servers. |
| [`potframe-team`](potframe-team) | Creates a team of PCs: join with an invite code, see who is in the team and who is online. |

## Try it

You need [Rust](https://rustup.rs/) and a C/C++ linker (Build Tools for Visual Studio on Windows, `build-essential` or `base-devel` on Linux). The first build downloads the Rust version pinned in `rust-toolchain.toml` (one time). From a program's folder:

```
cd potframe-hash
cargo run --release -- path/to/folder
```

Prebuilt `potframe-send` and `potframe-team` programs for Windows and Linux are published on the Releases page when a version is tagged. Every pull request also builds them: open the pull request's checks, then the `build` run, and download the files under Artifacts. You can start the same build by hand from the Actions tab (`build`, Run workflow, pick a branch). `potframe-render` also needs Blender installed.

**Making a release:** raise the version in all four `potframe-*/Cargo.toml` files (and their `Cargo.lock` entries) in a pull request. When it is merged to `main` and the `build` run on `main` passes on that commit, the `auto-tag` workflow creates the `v<version>` tag there, and the `release` workflow builds and publishes the four files. If that build fails, fix `main`: the next commit whose build passes gets the tag. If the version is not raised, nothing is tagged. The four programs must share one version.

## How development works

Every feature starts as an [OpenSpec](https://github.com/Fission-AI/OpenSpec) change in [`openspec/changes`](openspec/changes) (proposal, spec, design, tasks) before any code is written. See [CONTRIBUTING.md](CONTRIBUTING.md) for branches, commit titles, pull requests and code style.

## License

[GPL-3.0](LICENSE)
