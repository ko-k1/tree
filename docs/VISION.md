# Vision

## Purpose

Make directory trees fast enough to feel instantaneous while preserving the
output people already expect from `tree(1)`.

## Problem

`tree` is a common inspection tool, but its traversal and formatting paths
carry avoidable overhead. On a warm-cache tree such as `/usr/include`, the
reference implementation takes roughly 100 ms in the benchmark environment,
while a raw directory walk takes only a few tens of milliseconds. That gap is
large enough to matter for interactive use and for scripts that scan many
trees.

## Goals

- Provide a Linux-first `tree` implementation with byte-identical output for
  the supported option surface when compared under `LC_ALL=C.UTF-8`.
- Use `openat(2)` and `getdents64(2)` directly, with `d_type` fast paths and
  fd-relative traversal.
- Avoid `stat` and path allocation unless the requested output requires them.
- Keep the implementation small, auditable, and dependent only on `libc`.
- Maintain a reproducible benchmark so performance claims can be checked.
- Establish a clear compatibility boundary: supported behavior is tested;
  unsupported behavior is rejected or documented.

## Non-goals

- Full upstream `tree` option parity in the alpha.
- HTML, XML, JSON, or other machine-readable output in the alpha.
- `--gitignore`, `--fromfile`, or pattern matching in the alpha.
- Parallel traversal by default. An opt-in bounded parallel path exists, but
  the default remains the streaming single-threaded path until parallel output
  and memory behavior justify the switch.
- Windows and macOS support in the current Linux-first phase.
- Locale-aware collation or charset selection in the alpha.

## Principles

- **Measure before optimizing.** A change that claims speed must come with a
  reproducible comparison and a correctness check. Parallelism is opt-in unless
  it wins without changing default ordering or memory expectations.
- **Compatibility before micro-optimization.** Output differences are defects,
  even when the faster path is tempting.
- **Keep the syscall boundary small.** All unsafe libc calls live in `sys.rs`;
  the walker and renderer work with safe Rust values.
- **Make the fast path explicit.** `d_type` answers the common case; symlink
  classification needs one follow `fstatat`, and other `stat` calls are opt-in
  through output options.
- **Determinism is a feature.** Sorting and output must not depend on hash-map
  iteration or scheduling.

## Success Criteria

- Supported flags match `tree` output on the fixture and `/usr/include`
  differential checks.
- The release binary is at least 2x faster than the reference `tree` on the
  benchmark corpora in this repository, and remains in the same order of
  magnitude as a raw `find` traversal.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
  `cargo test` pass before a change is considered complete.
- Benchmark and limitation evidence is recorded in [STATUS.md](STATUS.md),
  not merely claimed in a README.
