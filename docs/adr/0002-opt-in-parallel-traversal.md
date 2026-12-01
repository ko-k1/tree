# ADR 0002: Opt-in deterministic parallel traversal

- Status: Accepted
- Date: 2026-12-01

## Context

The default alpha walker is a depth-first, single-threaded streaming traversal.
Upstream `tree` 2.1.0 has a similar streaming path (`read_dir` + `listdir`) and
a separate full-tree path (`unix_getfulltree`) for options that need the whole
tree. The next requested step was bounded multi-threaded subtree traversal
without changing output order.

Two constraints dominate the design:

- Output must remain byte-identical and deterministic; independent workers must
  not interleave bytes or change depth-first connector state.
- Parallelism must not make the common plain-output path slower by default.
  The streaming path is faster than a retained tree on flat and deep corpora,
  and measurement showed that parallel setup does not reliably pay off for plain
  output.

## Decision

- Keep the streaming walker as the default and for `-j 1`.
- Add `-j N` / `--jobs N` as a tree-rs extension. `N` is the total worker budget,
  including the main thread; `N = 1` means sequential.
- For `N > 1`, use a full-tree traversal:
  - each directory reads and sorts its entries, opens child directories in the
    parent, and either scans a child inline or spawns a scoped worker;
  - a worker needs one permit from an `AtomicUsize` initialized to `N - 1`;
  - workers currently engage only for directories with at least 32 entries;
  - workers return an immutable `DirNode` child, and the parent joins handles in
    sorted item order;
  - the completed tree is rendered sequentially in depth-first order.
- Keep child directory descriptors owned by the worker that scans them; the
  parent opens the descriptor before the spawn, so no worker borrows a parent fd.
- Reuse one 64 KiB directory buffer per worker with a thread-local buffer rather
  than allocating 64 KiB for every directory.
- Do not make parallel traversal the default. Revisit only with evidence that it
  wins without a memory or error-behavior regression.

## Consequences

Benefits:

- `-j N` gives a bounded, deterministic parallel mode with no output
  interleaving and no new dependencies.
- Some metadata- and formatting-heavy runs improved in the benchmark
  environment, but the result was not stable. In repeated seven- and nine-run
  comparisons, one `-h` run improved the mixed corpus from 13.2 ms sequential
  to 8.3 ms at `-j 4`, and one `-C` run improved `/usr/include` from 81.2 ms to
  55.3 ms; another `-C` run regressed mixed from 13.8 ms to 25.2 ms and
  `/usr/include` from 60.0 ms to 92.0 ms.
- The default remains the streaming path. Plain-output runs showed no reliable
  parallel gain; making parallel the default was not justified.
- A single-threaded `-j 1` invocation follows the same code path as the default.

Costs and risks:

- The parallel path retains the whole tree's arenas, names, and metadata until
  rendering finishes. The streaming path retains only the current directory and
  its ancestors.
- A fatal scan error, such as malformed directory data, aborts the parallel
  build before entries are rendered; the streaming path may already have emitted
  those lines. Ordinary `getdents64` errors end the directory instead and are
  not fatal, matching upstream's `readdir` behavior. Successful output is
  identical.
- The threshold and worker count are heuristics. Flat directories and
  single-child chains have little or no sibling work.
- Parallel output is rendered on the main thread. This preserves ordering but
  means formatting is not fully parallelized; the measured gains come from
  overlapping reads, stats, and sorting.
- The benchmark evidence is from one host with run-to-run variance; it is not a
  universal speedup claim.

## Alternatives

- **Parallel by default**: rejected for now because plain-output measurements
  showed no reliable win and the full-tree path increases memory. The opt-in
  flag leaves the fast streaming default intact.
- **Parallel streaming with per-subtree output buffers**: could overlap
  formatting, but still needs an ordered buffering layer and can retain output
  for many subtrees. Deferred until the simpler in-memory tree is understood.
- **Unbounded thread-per-directory**: rejected; it risks fd/thread exhaustion and
  scheduler overhead on wide trees.
- **Third-party thread pool**: rejected for the alpha because `libc` remains the
  only dependency; scoped threads cover the required ownership model.
