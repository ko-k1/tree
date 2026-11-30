# Project Status

Last reviewed: 2026-12-01

## Current State

The repository contains a working alpha implementation of `tree-rs` (Cargo
package version `0.1.0-alpha.1`). It builds a single `tree` binary from four
modules, has 27 passing tests (6 CLI unit tests and 21 integration tests), and
has a reproducible benchmark harness. No tagged release or packaged artifact
exists yet.

Supported options are `-a`, `-d`, `-L`, `-f`, `-i`, `-n`, `-C`, `-F`, `-s`,
`-h`, `-U`, `-r`, `--noreport`, `--dirsfirst`, `--sort=name|none`, and
`--color=auto|always|never`. Only one root path is accepted.

## Verified

- `cargo fmt --check` passes.
- `cargo clippy --all-targets -- -D warnings` passes.
- `cargo test` passes: 6 unit tests and 21 integration tests.
- `cargo build --release` produces `target/release/tree`.
- Differential output matches `tree` 2.1.0 on the integration fixture under
  `LC_ALL=C.UTF-8` for: default listing, `-a`, `-d`, `-i`, `-f`, `-L 2`, `-F`,
  `-s`, `-h`, `-r`, `--dirsfirst`, `-U`, and color (`-C`, including `-C -F`).
- On `/usr/include` (40,807 output lines), `tree-rs -n --noreport` is
  byte-identical to `tree -n --noreport` under `LC_ALL=C.UTF-8`.
- Root cases match for default, `-s`, `-h`, `-F`, `-C`, `-C -F`, `-d`, and
  `-f`: missing paths, regular files, broken symlinks, and symlinks to
  directories or files.
- Child symlink-to-directory entries match for default, `-s`, `-F`, `-C`,
  `-C -F`, `-d`, `--dirsfirst`, and `-U`: they are counted and sorted as
  directories but not descended, and their targets are classified and colored.
- Root error behavior matches observed `tree` behavior: a missing root exits
  2 with a zero summary; a file root, broken symlink, or permission-denied
  directory prints `[error opening dir]`, exits 0, and counts the root as one
  file. A symlink used as the root keeps symlink metadata while its target is
  traversed.
- Benchmark medians across three 7-run sessions (warm cache, stdout
  `/dev/null`, this aarch64/btrfs machine) ranged: 7.4-9.8 ms vs 47.0-51.6 ms
  (wide), 4.6-6.2 ms vs 16.5-23.0 ms (deep), 3.8-7.0 ms vs 25.2-29.3 ms
  (mixed), and 24.9-29.9 ms vs 106.4-124.2 ms (`/usr/include`). Output
  verification passed for every case. See [ROADMAP.md](ROADMAP.md) for what this
  does not establish.

## Partial or Missing

- Only one root path is supported; upstream accepts multiple.
- Common upstream options are not implemented: `-p`, `-u`, `-g`, `-D`, `-t`,
  `-x`, `-P`, `-I`, `-l`, `-q`, `-R`, `-H`, `-J`, `-X`, `--gitignore`,
  `--fromfile`, `--filelimit`, `--prune`, `--si`, `--du`, and others.
- Sorting is bytewise. There is no locale collation, `--sort=size|mtime|ctime`,
  or `--ignore-case`.
- Output always uses UTF-8 connectors. There is no `--charset` / ASCII mode,
  so the alpha does not match `tree` when the reference runs under `LC_ALL=C`.
- Color mapping is verified on the fixture for directories, regular files,
  executable files, symlinks, broken symlinks, and fifos. Character devices,
  block devices, and sockets are mapped but not exercised by an integration
  test.
- There is no terminal-width handling, paging, or output file option.
- The traversal is single-threaded and recursive.
- Benchmarking covers warm caches and `/dev/null` output only; cold-cache,
  TTY, pipe, memory, and multi-filesystem behavior are not measured.
- There is no packaging, installation script, man page, or release tag.

## Unverified

- The claim that this is the world's fastest `tree`. The current evidence is
  limited to one machine and the recorded corpora.
- Behavior on filesystems where `d_type` is frequently `DT_UNKNOWN`, such as
  some network or FUSE filesystems.
- Directory arenas approaching the 32-bit offset limit, or recursion deep
  enough to exhaust the stack.
- Byte-for-byte behavior for non-UTF-8 names against upstream, especially
  when upstream applies locale collation.
- Correctness on x86_64, musl, non-btrfs filesystems, or kernels older than
  the development environment.
- Socket, character-device, and block-device suffix and color combinations.

This file describes present reality, not planned work. Keep plans in
[ROADMAP.md](ROADMAP.md), and avoid treating a passing test as evidence for
behavior the test does not exercise.
