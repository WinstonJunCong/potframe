# Contributing to PotFrame

## Workflow

1. Open an issue (use the template). Title in Conventional Commits style.
2. Start an OpenSpec change for it (`openspec new change <name>`), write the specs, design and tasks. **No code before the spec.**
3. Branch from `main`, implement the tasks, tick them off.
4. Open a PR using the template. The title is a Conventional Commit.

## Branches

`type/short-name`, e.g. `feat/potframe-hash`, `fix/symlink-loop`, `docs/contributing`.
Types: `feat`, `fix`, `docs`, `test`, `refactor`, `ci`, `chore`.

## Commits and PR titles

[Conventional Commits](https://www.conventionalcommits.org): `type(scope): summary`, imperative, lowercase.

```
feat(hash): print BLAKE3 for each file
fix(hash): skip symlinks instead of following them
```

## Issues

Same title style as commits. The template asks for: goal, done when, linked OpenSpec change.

## Code

- Smallest complete change. No abstractions, options or dependencies nobody asked for.
- Comment only the *why*. Known limits get `// shortcut: <limit>, <when to upgrade>`.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` are clean. CI runs `fmt` on Linux and `clippy` on Windows and Linux.
- New dependencies need a licence listed in `deny.toml` (CI runs `cargo deny`). PotFrame is GPL-3.0, so only add a licence to that list if it can ship in a GPL-3.0 binary.
- The Rust version is pinned in `rust-toolchain.toml`. Moving it is its own change; fix any new clippy warnings in the same PR.
- New logic comes with a test (`cargo test`).

## Specs

Every feature starts as an OpenSpec change in `openspec/changes/`. Check it with `openspec validate <name>`. Archive it when the feature ships.
