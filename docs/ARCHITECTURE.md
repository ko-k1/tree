# Architecture

## Overview

`tree-rs` is a single-threaded, depth-first directory walker with a small
formatting layer. It has no runtime dependency beyond the C library and no
async runtime. The current alpha supports one root path per invocation.

The traversal path is deliberately close to the kernel interface:

```text
CLI -> Config -> Walker -> DirReader (openat/getdents64)
                       -> items + arena -> sort
                       -> Output (buffered write) -> stdout
```

## Components and Ownership

- `src/main.rs` owns process wiring: install the default `SIGPIPE` behavior,
  parse arguments, dispatch help/version/run, and map errors to exit codes.
- `src/cli.rs` owns the option model and parsing. It produces a `Config`
  without touching the filesystem.
- `src/sys.rs` is the only unsafe boundary. It owns directory file descriptors,
  `getdents64` parsing, `fstatat`, `readlinkat`, low-level `write`, TTY
  detection, and `SIGPIPE` setup.
- `src/walk.rs` owns traversal policy: filtering, sorting, depth limits,
  connector selection, directory/file counts, and error-line placement.
- `src/render.rs` owns byte formatting: colors, suffixes, sizes, and the final
  summary. It writes to a 64 KiB buffer and flushes with `write(2)`.

## Boundaries

- The walker never calls libc directly; it uses the typed helpers in `sys.rs`.
- The renderer never reads the filesystem. The walker resolves everything the
  renderer needs (type, mode, symlink target, broken-link status, size).
- Names are raw bytes (`OsStr`/`[u8]`), not `String`. Non-UTF-8 names pass
  through unchanged; the output layer does not validate encoding.
- The alpha accepts exactly one root. Multiple roots are rejected rather than
  silently ignored.

## Important Flows

1. `cli::parse` collects short flags, level arguments, long options, and one
   path. Invalid levels and unsupported options fail before any traversal.
2. `walk::run` resolves color mode (`-C`, `-n`, or TTY auto-detection), opens
   the root with `O_DIRECTORY`, and writes the root line.
3. For each directory, `DirReader::read_entries` calls `getdents64` into a
   64 KiB reusable buffer. It skips `.` and `..`, optionally hides dotfiles,
   copies each name into a NUL-terminated arena, and records offset, length,
   and `d_type`.
4. The walker resolves `DT_UNKNOWN` with `fstatat`. Symlinks are lstat'ed for
   their own metadata, followed once with `fstatat` to classify and count the
   target, and read with `readlinkat`. Broken targets are remembered for color.
   `fstatat` is also used for size or executable-classification output.
5. Items are sorted by raw name bytes (or left in readdir order with `-U`),
   optionally with directories first and/or reversed.
6. The walker emits the prefix, connector, optional size, name, suffix, and
   symlink target. Child directories are opened with
   `openat(parent_fd, name, O_NOFOLLOW | O_DIRECTORY)` and traversed
   immediately, so the parent descriptor stays valid without path rebuilding.
7. The summary is emitted unless `--noreport` is set. The root is counted only
   when at least one entry was displayed, matching the observed reference
   behavior.

## Constraints and Trade-offs

- **Linux-only.** The implementation relies on `getdents64` and Linux `d_type`
  constants. Portability would require a separate backend.
- **Single-threaded alpha.** Traversal is depth-first and synchronous. This
  keeps ordering deterministic and avoids cross-thread sorting complexity.
- **Byte-order sorting.** Names are compared as raw bytes, which is fast and
  matches a `C.UTF-8` reference. Locale collation (`strcoll`) is deliberately
  deferred.
- **UTF-8 output.** Connectors and indentation use UTF-8 box drawing. The
  alpha does not switch to ASCII graphics in the `C` locale.
- **No per-entry path allocation by default.** Full paths (`-f`) allocate a
  `PathBuf` per displayed entry; the default path uses the arena name.
- **Arena width.** Directory names are stored with 32-bit offsets, so a single
  directory's arena is limited to roughly 4 GiB of name bytes. This is far
  beyond realistic directory sizes but is an explicit alpha limit.
- **Recursion depth.** Traversal uses function recursion. Extremely deep trees
  can exhaust the process stack; a bounded iterative walker is future work.
- **Symlinks are not traversed.** A child directory symlink is displayed and
  classified by its target, counted as a directory, and not descended; the
  target is statted for classification. A root symlink is followed for opening
  but displayed with symlink metadata.

Keep this document aligned with the implemented system. Record consequential
changes in `adr/` rather than turning this page into a decision history.
