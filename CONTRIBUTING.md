# Contributing

## Before Starting

- Read [README.md](README.md), [docs/VISION.md](docs/VISION.md), and the
  relevant architecture or status notes.
- For substantial changes, discuss the proposed scope before implementation.
- Check existing issues and avoid duplicating active work.

## Changes

- Keep each change focused and explain its purpose.
- Add or update tests and documentation when behavior changes.
- Run the checks relevant to the changed area.
- Do not include secrets, credentials, generated clutter, or unrelated changes.
- Behavior changes require a `CHANGELOG.md` entry. Changes to verified
  capability or known gaps should update `docs/STATUS.md`.

## Verification

Run from the repository root:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

For a performance or compatibility change, also run:

```sh
python3 bench/gen.py --force
python3 bench/run.py
```

The benchmark corpus is generated under `bench/corpus/` and is gitignored.
Benchmark numbers are diagnostics, not a merge gate; report the hardware,
cache state, iteration count, and whether output verification passed.

Differential comparisons with upstream `tree` must use
`LC_ALL=C.UTF-8 tree`, because the alpha sorts raw name bytes and always
emits UTF-8 connectors.

## Commits

Use one commit per concern with a subject in the form `type(scope): outcome`.
Type is one of `feat`, `fix`, `refactor`, `docs`, `test`, `chore`, `perf`, or
`ci`; scope names the package or area and is omitted for cross-cutting changes.
Write the subject in present tense, lower case, without a trailing period, and
explain what changed and why in the body.

Enable the repository commit template with:

```sh
git config commit.template .gitmessage
```

## Pull Requests

Describe the problem, the change, verification performed, and known limitations.
Include the exact commands run and any benchmark or differential evidence.
Call out unsupported behavior rather than implying full `tree` parity.
