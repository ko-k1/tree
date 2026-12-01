# ADR 0001: Rust, Linux-first, and raw directory syscalls

- Status: Accepted
- Date: 2026-12-01

## Context

The repository started empty apart from project templates. The goal is a
`tree(1)`-compatible command that is substantially faster than the existing
implementations on Linux while remaining maintainable. The first language
comparison considered Rust, C++, C, Zig, and Go. C++ can reach the same peak
performance, but the hot path needs manual buffer parsing and many raw file
descriptor operations; those are exactly the places where memory-safety and
ownership mistakes are costly. Rust offers comparable low-level control with
a safer default and a mature test/tooling loop.

The target environment is Linux on aarch64, with a modern kernel and btrfs.
The benchmark corpus is dominated by directory traversal and formatting, not
by computation, so the implementation strategy matters more than language
microbenchmarks.

## Decision

- Use stable Rust (edition 2024, minimum Rust 1.85) with `libc` as the only
  runtime dependency.
- Keep the alpha Linux-only. Use `openat(2)`, `getdents64(2)`, `fstatat(2)`,
  `readlinkat(2)`, and direct `write(2)` through a narrow backend in
  `src/sys.rs`.
- Use a depth-first, single-threaded walk for deterministic output and a
  simple ownership model. ADR 0002 later adds an opt-in parallel path; the
  default remains this streaming walk.
- Emit UTF-8 box drawing and sort names by raw bytes. Compare against
  `LC_ALL=C.UTF-8 tree` so the benchmark has a stable reference.
- Support one root path in the alpha and reject unsupported options rather
  than silently approximating them.

## Consequences

Benefits:

- The unsafe surface is small and localized; directory descriptors are owned
  by `DirReader` and closed on drop.
- The hot path avoids per-entry `stat` calls where `d_type` is decisive, plus
  path allocation and UTF-8 validation unless the requested output needs them.
  Classifying a symlink's target costs one follow `fstatat`.
- Cargo provides formatting, linting, unit tests, and integration tests
  without additional infrastructure.

Costs and risks:

- Linux-specific code and constants; a portable backend remains future work.
- `getdents64` record parsing must defend against malformed or truncated
  records because it reads a byte buffer.
- Byte sorting differs from locale-aware `tree` output outside `C`/`C.UTF-8`.
- Recursive traversal and the 32-bit arena offset are known alpha limits.
- The alpha is not feature-complete; the supported surface must stay clearly
  documented.

## Alternatives

- **C++**: equally capable of the required syscall-level performance, but
  higher manual memory-management risk in the parser and traversal code.
  Rejected for this project's safety and maintenance priorities.
- **C**: smallest runtime and predictable code generation, but more
  boilerplate and a weaker safety/tooling story for the same hot path.
- **Zig**: compelling low-level control, but a less mature ecosystem for the
  expected contributors and packaging.
- **Go**: fast enough for many tools, but runtime and garbage-collection
  costs are unnecessary for a syscall-bound CLI; also less direct control
  over directory buffers.
