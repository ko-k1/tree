# Roadmap

## Direction

Build a trustworthy fast `tree`: first make the supported surface exact and
well tested, then widen compatibility and only then pursue parallelism or
higher-risk optimizations. Performance work must keep the differential tests
green and must be reproducible with `bench/run.py`.

## Next

1. **Harden the compatibility boundary.** Add fixtures for child-directory
   permission failures, names containing newlines and control bytes, non-UTF-8
   names, empty directories, and wide directories. Completion: the supported flags match
   upstream under `LC_ALL=C.UTF-8` on every fixture, or the difference is
   documented as an intentional alpha limit.
2. **Add the cheap metadata options.** Implement `-p`, `-u`, `-g`, and
   `--inodes` using one `fstatat` per displayed entry only when requested.
   Completion: differential tests cover each flag and the default fast path
   makes no additional syscalls.
3. **Make sorting and character-set policy explicit.** Decide whether the
   default should remain bytewise or gain a locale-aware mode, and add a
   `--charset` or ASCII-graphics path if it can be done without slowing the
   UTF-8 default. Record the decision in an ADR.
4. **Raise benchmark rigor.** Collect cold-cache, pipe, TTY, and peak-memory
   numbers; test on x86_64 and at least one non-btrfs filesystem; add a
   regression threshold to the benchmark report (not a flaky CI gate).
   Completion: `docs/STATUS.md` lists reproducible environment-specific
   evidence and the remaining uncertainty.
5. **Evaluate parallel traversal.** Prototype work-stealing or a bounded
   directory queue, but keep deterministic output. Adopt only if the measured
   gain survives sorting and formatting costs. Completion: an ADR with
   benchmark evidence and a rollback story.

## Later

- Multiple root paths and upstream's full argument grammar.
- Remaining common options: `-D`, `-t`, `-x`, `-P`, `-I`, `-l`, `--filelimit`,
  `--prune`, `--si`, and `--du`.
- HTML, XML, and JSON output; `--gitignore`; `--fromfile`.
- A bounded iterative walker for extremely deep trees.
- Packaging for common Linux distributions and a man page.
- Consideration of a non-Linux backend, without compromising the Linux fast
  path.

Priorities may change as requirements and evidence change. Move completed
work to [STATUS.md](STATUS.md) rather than keeping a second status ledger here.
