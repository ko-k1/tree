# Project Status

Last reviewed: 2026-12-01

## Current State

The repository contains a working alpha implementation of `tree-rs` (Cargo
package version `0.1.0-alpha.1`). It builds a single `tree` binary, has 37
passing tests (8 CLI unit tests and 29 integration tests), and has a reproducible
benchmark harness. The default traversal is streaming and single-threaded;
`-j N` opts into bounded parallel subtree traversal. No tagged release or
packaged artifact exists yet.

Supported options are `-a`, `-d`, `-L`, `-f`, `-i`, `-n`, `-C`, `-F`, `-s`,
`-h`, `-U`, `-r`, `-j N`, `--jobs N`, `--noreport`, `--dirsfirst`,
`--sort=name|none`, and `--color=auto|always|never`. Only one root path is
accepted. `-j` is a tree-rs extension; upstream 2.1.0 has no parallel option.

## Verified

- `cargo fmt --check` passes.
- `cargo clippy --all-targets -- -D warnings` passes.
- `cargo test --locked` passes: 8 unit tests and 29 integration tests.
- `cargo build --release --locked` produces `target/release/tree`.
- Differential output matches `tree` 2.1.0 on the integration fixture under
  `LC_ALL=C.UTF-8` for: default listing, `-a`, `-d`, `-i`, `-f`, `-L 2`, `-F`,
  `-s`, `-h`, `-r`, `--dirsfirst`, `-U`, and color (`-C`, including `-C -F`).
  It also covers the source-derived edges `-d -F`, `--dirsfirst -r`, `-h -s`,
  and `-C -n`.
- On `/usr/include` (40,807 output lines), `tree-rs -n --noreport` is
  byte-identical to `tree -n --noreport` under `LC_ALL=C.UTF-8` at `-j 1`,
  `-j 4`, and `-j 8`.
- Root cases match for default, `-s`, `-h`, `-F`, `-C`, `-C -F`, `-d`, and
  `-f`: missing paths, regular files, broken symlinks, and symlinks to
  directories or files.
- Child symlink-to-directory entries match for default, `-s`, `-F`, `-C`,
  `-C -F`, `-d`, `--dirsfirst`, and `-U`: they are counted and sorted as
  directories but not descended, and their targets are classified and colored.
- Non-UTF-8 names and valid UTF-8 names containing control bytes are escaped
  like upstream's `printit` (`\377`, `\012`, and so on), including the same
  escaping for symlink targets.
- Root error behavior matches observed `tree` behavior: a missing root exits
  2 with a zero summary; a file root, broken symlink, or permission-denied
  directory prints `[error opening dir]`, exits 0, and counts the root as one
  file. A symlink used as the root keeps symlink metadata while its target is
  traversed.
- A full `/` walk, including `/proc`, completes with status 0. `getdents64`
  errors such as procfs `EINVAL`/`EACCES` end the current directory instead of
  aborting the walk, matching upstream's `readdir` behavior.
- The parallel walker is checked against the streaming walker for output and
  status with default flags, `-s -F -f`, `-d -F --dirsfirst -r`, `-L 2`,
  `-i -F`, and `-a -C -F`, and against the reference for `/usr/include` and the
  fixture at several worker counts.
- Benchmark medians across three 9-run sessions on 2026-12-01 (warm cache,
  stdout `/dev/null`, an aarch64/btrfs setup) ranged: 7.9-9.2 ms vs
  47.3-51.4 ms (wide), 2.7-3.0 ms vs 11.5-12.4 ms (deep), 2.8-3.8 ms vs
  23.6-25.4 ms (mixed), and 22.5-24.2 ms vs 102.6-111.4 ms (`/usr/include`).
  Output verification passed for every case. Host load was not controlled;
  medians are not directly comparable across benchmark tables. These numbers
  predate the smaller `Item` layout in both walkers
  ([#1](https://github.com/ko-k1/tree/pull/1),
  [#2](https://github.com/ko-k1/tree/pull/2)) and have not been re-measured on
  that setup.
- The smaller `Item` layout was compared with the previous tree-rs version on
  2026-12-23 (interleaved warm-cache runs, aarch64/f2fs under `proot`, which
  slows file syscalls). The wide corpus improved from 28.0 ms to 21.9 ms by
  default and from 17.2 ms to 13.0 ms at `-j 4`; mixed and `/usr/include`
  showed no measurable time change in either mode. At `-j 4`, peak memory for
  plain listings fell from 4.2-6.0 MiB to 2.8-3.4 MiB across the three cases,
  and with `-s` it rose from 4.2-5.8 MiB to 4.6-6.0 MiB.
- Repeated seven- and nine-run comparisons of the opt-in parallel path were
  inconsistent: one `-h` run improved mixed 13.2 ms to 8.3 ms and a `-C` run
  improved `/usr/include` 81.2 ms to 55.3 ms, while another `-C` run regressed
  mixed 13.8 ms to 25.2 ms and `/usr/include` 60.0 ms to 92.0 ms. Plain output
  showed no reliable gain. The default therefore remains sequential; see
  [UPSTREAM.md](UPSTREAM.md) and
  [ADR 0002](adr/0002-opt-in-parallel-traversal.md).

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
- The default traversal is single-threaded and recursive. The opt-in parallel
  path is also recursive and retains the full tree until rendering.
- A failed `readlinkat` prints no target text; upstream prints a literal error
  placeholder. This is an unexercised output divergence.
- Environment color controls (`NO_COLOR`, `CLICOLOR`, `CLICOLOR_FORCE`) are not
  implemented; only flags and TTY detection are honored.
- Benchmarking covers warm caches and `/dev/null` output only; cold-cache,
  TTY, pipe, and multi-filesystem behavior are not measured. Peak memory is
  measured only at `-j 4`, on small trees under `proot`.
- There is no packaging, installation script, man page, or release tag.

## Unverified

- The claim that this is the world's fastest `tree`. The current evidence is
  limited to one machine and the recorded corpora.
- Whether `-j N` helps on filesystems with slow `lstat`/`DT_UNKNOWN`, or at
  worker counts above 8. The current parallel evidence is from one host.
- Behavior on filesystems where `d_type` is frequently `DT_UNKNOWN`, such as
  some network or FUSE filesystems.
- Directory arenas approaching the 32-bit offset limit, or recursion deep
  enough to exhaust the stack.
- Exhaustive byte-for-byte behavior for arbitrary valid/non-UTF-8 names under
  non-C locales, especially when upstream applies locale collation or wide
  character printability differs. The C.UTF-8 control-byte and invalid-byte
  paths are covered.
- Correctness on x86_64, musl, non-btrfs filesystems, or kernels older than
  the development environment.
- Socket, character-device, and block-device suffix and color combinations.

This file describes present reality, not planned work. Keep plans in
[ROADMAP.md](ROADMAP.md), source-level compatibility notes in
[UPSTREAM.md](UPSTREAM.md), and avoid treating a passing test as evidence for
behavior the test does not exercise.
