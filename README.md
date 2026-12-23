# tree-rs

A fast, Linux-first implementation of the classic `tree(1)` directory listing
command. The current state is an **alpha**: the core listing path works and is
measured, but this is not yet a full drop-in replacement for upstream `tree`.
The default path is streaming and single-threaded; bounded parallel traversal
is available with `-j N`.

## Why

`tree` is useful and ubiquitous, but its output path was not designed around
raw directory syscalls. `tree-rs` keeps the familiar output while using
`openat(2)` and `getdents64(2)` directly, avoiding per-entry allocation and
avoiding `stat` calls for ordinary entries whose `d_type` is decisive.

## Status

- Version: `0.1.0-alpha.1` (source draft; no tagged release yet).
- Platform: Linux only.
- One root path per invocation.
- Supported options: `-a`, `-d`, `-L`, `-f`, `-i`, `-n`, `-C`, `-F`, `-s`,
  `-h`, `-U`, `-r`, `-j N`, `--jobs N`, `--noreport`, `--dirsfirst`,
  `--sort=name|none`, and `--color=auto|always|never`.
- Output uses UTF-8 box drawing and byte-order name sorting. It does not use
  locale collation or select an ASCII graphics charset. For byte-identical
  comparisons with upstream `tree`, use `LC_ALL=C.UTF-8`.
- Color is enabled automatically when stdout is a TTY. `-n` disables
  automatic color, but an explicit `-C` still forces it.

See [docs/STATUS.md](docs/STATUS.md) for the verified surface and known gaps.

## Build

Requires Linux and Rust 1.85 or newer.

```sh
cargo build --release
./target/release/tree -n .
```

Run the checks:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Usage

```sh
# Default listing; color only when stdout is a terminal.
tree

# Two levels, directories only.
tree -d -L 2 .

# Include hidden entries, mark file types, and omit the summary.
tree -a -F --noreport src

# Print sizes in bytes, or human-readable units.
tree -s .
tree -h .

# Opt into parallel subtree traversal (default remains sequential).
tree -j 4 -s /usr/include
```

Use `tree --help` for the complete alpha option list. Note that `-h` means
human-readable sizes, not help, matching upstream `tree`.

## Performance

Preliminary results from three benchmark sessions on 2026-12-01. Each session
used nine warm-cache runs with stdout sent to `/dev/null`, after verifying
output byte-for-byte against `tree`. The table shows the range of the three
session medians. The machine is an Arch Linux ARM aarch64 system with an
8-core Qualcomm Oryon CPU, 15 GiB RAM, and btrfs. Reference: `tree` 2.1.0.
The default is the streaming single-threaded path; `-j` results are tracked
separately because they are workload-dependent.

| Corpus | tree-rs | tree | Relative |
| --- | ---: | ---: | ---: |
| 20,000 files in one directory | 7.9-9.2 ms | 47.3-51.4 ms | 5.5-6.3x |
| 300 nested directories | 2.7-3.0 ms | 11.5-12.4 ms | 4.0-4.2x |
| 100 dirs x 100 files | 2.8-3.8 ms | 23.6-25.4 ms | 6.6-8.5x |
| `/usr/include` (40,807 entries) | 22.5-24.2 ms | 102.6-111.4 ms | 4.6-4.9x |

That table predates a smaller in-memory entry layout
([#1](https://github.com/ko-k1/tree/pull/1),
[#2](https://github.com/ko-k1/tree/pull/2)) and has not been re-measured on the
same setup. The next table compares tree-rs before and after that change, using
medians of 41 to 336 interleaved warm-cache runs per row on 2026-12-23:

| Corpus | Mode | Before | After | Speedup |
| --- | --- | ---: | ---: | ---: |
| 20,000 files in one directory | default | 28.0 ms | 21.9 ms | 1.25x |
| 100 dirs x 100 files | default | 47.2 ms | 47.2 ms | none measurable |
| `/usr/include` (8,943 entries) | default | 153.6 ms | 150.0 ms | none measurable |
| 20,000 files in one directory | `-j 4` | 17.2 ms | 13.0 ms | 1.30x |
| 100 dirs x 100 files | `-j 4` | 43.6 ms | 43.2 ms | none measurable |
| `/usr/include` (8,943 entries) | `-j 4` | 125.7 ms | 128.6 ms | none measurable |

These runs used f2fs under `proot`, which intercepts and slows file syscalls.
Compare only the before and after values within a row: the absolute times are
not comparable with the first table, and the default and `-j 4` rows come from
separate sessions. Speedup is the median of the paired run ratios.

These numbers are evidence for this implementation on this machine, not a
universal "fastest" claim; run-to-run variance is material. The opt-in parallel
path was workload- and run-dependent on formatting-heavy `-h`/`-C` runs and did
not reliably help plain output; that is why it is not the default. Re-run them
locally:

```sh
cargo build --release
python3 bench/gen.py --force
python3 bench/run.py
```

The benchmark generator writes deterministic wide, deep, and mixed corpora to
`bench/corpus/` (gitignored). `bench/run.py` also measures `/usr/include` when
it exists.

## Compatibility Notes

- `-U` disables sorting entirely; as with upstream, `-r` has no effect then.
- `-F` follows upstream's display behavior: directories get `/` unless `-d`
  suppresses it, fifos get `|`, sockets `=`, and executable regular files `*`.
  Symlinks display their target and do not get an extra `@`; the target itself
  is classified and colored. A symlink to a directory is sorted and counted as
  a directory, but is not descended.
- Names use upstream-style escaping: valid UTF-8 is printed as text, while
  control bytes and invalid UTF-8 are emitted as octal escapes such as `\012`
  and `\377`; symlink targets are escaped the same way.
- `-d` reports only directory counts and suppresses directory suffixes under
  `-F`.
- `-h` takes precedence over `-s` regardless of option order, and forced color
  (`-C`) wins over `-n` even when `-n` appears later, matching upstream.
- `--dirsfirst -r` keeps directories grouped before files and reverses only the
  name comparison inside each group.
- `-j N` is a tree-rs extension; upstream `tree` 2.1.0 has no parallel option.
  Parallel traversal builds a subtree in memory and renders it in deterministic
  order. The default remains `-j 1`.
- A missing root exits with status 2. An existing but unreadable root prints
  `[error opening dir]`, keeps upstream's observed exit status 0, and counts
  the root as one file. This includes broken symlinks and symlinks to files.
- A `getdents64` error while reading an opened directory ends that directory
  instead of aborting the walk, keeping entries already collected. This matches
  upstream's `readdir` behavior and matters for procfs pseudo-directories that
  return `EINVAL` or `EACCES`.
- A symlink used as the root is shown with symlink metadata and an `@` suffix
  under `-F`; its directory target is still traversed.
- `--sort=none` and `--color=...` are alpha extensions; upstream `tree` 2.1.0
  does not accept those two spellings.
- `-q` is explicitly rejected in this alpha.

## Documentation

See [docs/INDEX.md](docs/INDEX.md). Release history is in
[CHANGELOG.md](CHANGELOG.md).

Key pages:

- [Vision](docs/VISION.md) — purpose, goals, and principles.
- [Architecture](docs/ARCHITECTURE.md) — components, data flow, and boundaries.
- [Status](docs/STATUS.md) — what is verified and what is still missing.
- [Roadmap](docs/ROADMAP.md) — intended next work.
- [Upstream comparison](docs/UPSTREAM.md) — source-level comparison with
  `tree` 2.1.0.
- [ADR 0001](docs/adr/0001-rust-linux-first.md) — Rust and Linux-first choices.
- [ADR 0002](docs/adr/0002-opt-in-parallel-traversal.md) — deterministic,
  opt-in parallel traversal.

## Project Policies

- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)
- [Support](SUPPORT.md)

## Agent Guidance

Repository-wide agent instructions are in [AGENTS.md](AGENTS.md), with
specialized guidance under [.agents/](.agents/). These files document working
agreements for this repository; they do not override project policy.
