# Architecture

## Overview

`tree-rs` is a depth-first directory walker with a small formatting layer. The
default path is streaming and single-threaded. An opt-in parallel path
(`-j N`, `N > 1`) builds sibling subtrees in bounded scoped threads and renders
the completed tree in deterministic order. There is no runtime dependency
beyond the C library and no async runtime. The current alpha supports one root
path per invocation.

The traversal path stays close to the kernel interface:

```text
CLI -> Config -> walk::run
                  |-- stream (default, -j 1)
                  |     DirReader (openat/getdents64)
                  |     -> items + arena -> sort -> Output -> stdout
                  |
                  `-- parallel (-j N)
                        scoped workers -> DirNode subtree
                        -> sort in each directory
                        -> sequential render -> Output -> stdout
```

## Components and Ownership

- `src/main.rs` owns process wiring: install the default `SIGPIPE` behavior,
  parse arguments, dispatch help/version/run, and map errors to exit codes.
- `src/cli.rs` owns the option model and parsing. It produces a `Config`
  without touching the filesystem.
- `src/sys.rs` is the only unsafe boundary. It owns directory file descriptors,
  `getdents64` parsing, `fstatat`, `readlinkat`, low-level `write`, TTY
  detection, and `SIGPIPE` setup.
- `src/walk.rs` dispatches to the streaming walker for `-j 1` and the parallel
  walker for `-j N` when `N > 1`.
- `src/walk/stream.rs` owns the default traversal policy: filtering, sorting,
  depth limits, connector selection, directory/file counts, and error-line
  placement. It renders while it walks and never retains a completed subtree.
- `src/walk/parallel.rs` owns bounded parallel traversal. Workers read and sort
  sibling directories, attach immutable `DirNode` children, and release their
  permit; the root then renders the completed tree sequentially.
- `src/render.rs` owns byte formatting: colors, suffixes, sizes, and the final
  summary. It writes through a 64 KiB buffer to stdout.

## Boundaries

- Both walkers use the typed helpers in `sys.rs`; neither calls libc directly.
- The renderer never reads the filesystem. The walkers resolve everything the
  renderer needs: type, mode, symlink target, broken-link status, and size.
- Names are raw bytes (`OsStr`/`[u8]`), not `String`. Non-UTF-8 names pass
  through unchanged; the output layer does not validate encoding.
- The alpha accepts exactly one root. Multiple roots are rejected rather than
  silently ignored.

## Important Flows

1. `cli::parse` collects short flags, level arguments, long options, `-j`, and
   one path. Invalid levels, invalid job counts, and unsupported options fail
   before any traversal.
2. `walk::run` dispatches on `Config::jobs`: `1` uses the streaming walker, and
   values greater than `1` use the parallel walker. The default is `1`.
3. Both paths resolve color mode (`-C`, `-n`, or TTY auto-detection), open the
   root with `O_DIRECTORY`, and write the root line. A symlink root is opened
   through its target but displayed with `lstat` metadata.
4. For each directory, `DirReader::read_entries` calls `getdents64` into a
   64 KiB buffer reused per worker. It skips `.` and `..`, optionally hides
   dotfiles, copies each name into a NUL-terminated arena, and records offset,
   length, and `d_type`.
5. The walker resolves `DT_UNKNOWN` with `fstatat`. Symlinks are lstat'ed for
   their own metadata, followed once with `fstatat` to classify and count the
   target, and read with `readlinkat`. Broken targets are remembered for color.
   `fstatat` is also used for size or executable-classification output.
6. Items are sorted by raw name bytes (or left in readdir order with `-U`),
   optionally with directories first and/or reversed. The directory grouping is
   applied before the reversible name comparison, matching upstream's
   `dirsfirst()` composition.
7. In the streaming path, child directories are opened with
   `openat(parent_fd, name, O_NOFOLLOW | O_DIRECTORY)` and traversed immediately,
   with child output and newlines written in order.
8. In the parallel path, `scan_dir` gathers and sorts one directory, opens child
   directories in the parent, and spawns a scoped worker only when the directory
   has at least `PARALLEL_MIN_ENTRIES` (32) entries and a permit is available.
   Otherwise the child is scanned inline. A worker returns an immutable
   `DirNode`; the parent joins handles in item order and attaches children to the
   matching metadata item.
9. The root count uses the completed tree's non-empty item set. The summary is
   emitted unless `--noreport` is set. The root is counted only when at least
   one entry was displayed, matching the observed reference behavior.

## Parallelism Model

- `jobs = cfg.jobs.max(1)` is the total worker budget including the main thread.
  `permits = jobs - 1`; a worker takes one permit before spawning and releases it
  after its subtree finishes. The main thread can therefore block on joins
  without consuming a permit.
- `std::thread::scope` gives workers access to `Config`, the permit counter, and
  their own `DirReader`. Child readers are opened before the spawn, so a worker
  never borrows a parent file descriptor.
- Only sibling subtrees run concurrently. A flat directory with many files has
  no sibling directory work, and a single-child chain has no fan-out; both stay
  effectively sequential.
- Output is not interleaved. The parallel path deliberately finishes the tree,
  then renders it in depth-first order on the main thread. Thread scheduling
  cannot change output bytes.
- The parallel tree retains metadata for the whole traversal. The streaming
  default retains only the current directory and its ancestors. This is the main
  reason parallel traversal is opt-in rather than the default.

## Constraints and Trade-offs

- **Linux-only.** The implementation relies on `getdents64` and Linux `d_type`
  constants. Portability would require a separate backend.
- **Streaming default, opt-in parallel.** Parallel traversal adds memory and
  thread setup; measured plain-output cases do not consistently beat the
  streaming path, so `-j 1` remains the default. Metadata-heavy runs can benefit
  from `-j`.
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
- **Recursion depth.** Both walkers use function recursion. Extremely deep trees
  can exhaust the process stack; a bounded iterative walker is future work.
- **Error atomicity differs in parallel mode.** Directory enumeration errors
  end that directory and are not fatal, matching upstream's `readdir` behavior.
  A fatal parse or write error in the streaming path may leave earlier lines
  emitted; the parallel path builds first, so it can abort before rendering its
  entries. Successful output is identical.
- **Symlinks are not traversed.** A child directory symlink is displayed and
  classified by its target, counted as a directory, and not descended; the
  target is statted for classification. A root symlink is followed for opening
  but displayed with symlink metadata.

The source-level comparison with upstream `tree` 2.1.0 is recorded in
[UPSTREAM.md](UPSTREAM.md). Keep this document aligned with the implemented
system. Record consequential changes in `adr/` rather than turning this page
into a decision history.
