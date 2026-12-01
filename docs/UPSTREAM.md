# Upstream source comparison

This document records a source-level comparison against upstream `tree` 2.1.0,
not just its binary output. The pinned checkout is:

- Tag: `2.1.0`
- Commit: `22a2e268206b8d2238a686458c4702f9b3689e5b`
- Source: <https://github.com/Old-Man-Programmer/tree>

Line references below are to that commit. The goal is to explain why tree-rs
behaves as it does and to make remaining divergences explicit.

## Upstream architecture

Upstream has two traversal shapes:

1. **Streaming traversal** (`tree.c:806 read_dir`, `list.c:137 listdir`). `read_dir`
   uses `opendir`/`readdir`, skips `.`, `..`, and (without `-a`) dotfiles,
   calls `getinfo` for each remaining name, and returns an array of entries.
   `listdir` sorts that array with the selected top-level comparator and walks it
   depth-first, printing each entry before descending. This is the normal path.
2. **Full-tree traversal** (`tree.c:874 unix_getfulltree`). Options such as
   `--du`, `--prune`, and some output modes need the complete tree; upstream
   explicitly warns that this path can use a large amount of memory.

`getinfo` (`tree.c:714`) does `lstat` first. For a symlink it does a follow
`stat`; if that fails it zeroes the target `stat` and marks the link orphaned.
The symlink's own `mode`, `size`, and inode come from `lstat`; the target type
(`isdir`), device, and inode drive filtering, sorting, counting, and suffix
display. A successful `readlink` is stored as `lnk`; failure stores the literal
placeholder `[Error reading symbolic link information]`.

The printer (`unix.c:41 unix_printfile`) prints the colored name, then applies
`Ftype(file->mode)` only when the entry is not a symlink. For a symlink it prints
`" -> "`, colors and prints the target, then applies `Ftype(file->lnkmode)`.
`Ftype` (`tree.c:1379`) returns `/` for a directory **only when `dflag` is
false**, `=`, `|`, `@`, or `*` for the other types. The directory suffix
suppression under `-d` is therefore upstream behavior, not an omission.

`dirsfirst` (`tree.c:1006`) groups directories before files and then calls
`basesort`; `reverse` is inside the name comparator, so it reverses names inside
each group rather than reversing the group boundary. `psize` (`tree.c:1366`)
uses 1024-based units for `-h`, starts the unit index at `K` for 1024 bytes, and
checks `hflag` before the byte-size form. Forced color is a persistent flag:
`parse_dir_colors` (`color.c:76`) keeps color when `force_color` is set, even if
`-n` appeared later.

## Findings that changed tree-rs

These were found by reading the pinned sources and then reproduced against the
reference binary:

- **`-d -F` directory suffix.** Upstream `Ftype` suppresses `/` when `dflag` is
  set. tree-rs previously printed `/` for directories under `-d`. Fixed by
  carrying `dirs_only` into `NameStyle` and suppressing the directory suffix.
  Covered by `dirs_only_classify_omits_directory_suffix`.
- **`--dirsfirst -r` grouping.** Upstream groups by `isdir` before applying the
  reversible name comparator. tree-rs previously reversed the group boundary.
  Fixed in both walkers by comparing the group first and applying reverse only
  to the name comparison. Covered by
  `dirsfirst_reverse_keeps_directories_before_files`.
- **Human-readable units.** Upstream indexes the unit character so that 1024
  bytes displays as `1.0K`. tree-rs had an off-by-one unit index and displayed
  `M`. Fixed in `render.rs`; covered by `human_sizes_use_the_correct_unit`.
- **`-h` versus `-s`.** Upstream `-h` sets both the size and human flags and
  `psize` checks `hflag` first. tree-rs made the last flag win, so `-h -s`
  printed bytes. Fixed so `-h` takes precedence regardless of order; covered by
  `human_size_wins_over_a_later_bytes_flag`.
- **Forced color versus `-n`.** Upstream `-C` sets `force_color`; `-n` sets
  `nocolor`, but `force_color` wins even when `-n` comes later. tree-rs made
  the last flag win. Fixed by making `-C`/forced color outrank `-n`; covered by
  `forced_color_wins_over_a_later_no_color_flag`.
- **Non-UTF-8 and control-byte name escaping.** Upstream `printit` takes the
  wide-character path for valid UTF-8 and the byte path for invalid UTF-8. The
  byte path escapes controls, backslash, and space, and prints other
  nonprintables as three-digit octal; valid UTF-8 control characters are also
  octal-escaped. tree-rs previously wrote raw bytes. Fixed by adding an
  upstream-style `write_printed` and applying it to both names and symlink
  targets; covered by `non_utf8_names_are_escaped_like_upstream`,
  `non_utf8_symlink_targets_are_escaped`, and
  `control_characters_in_names_are_escaped`.

## Intentional divergences

These are design choices or alpha limits, not accidental mismatches:

- **Parallel traversal is an extension.** Upstream 2.1.0 has no `-j`/`--jobs`.
  tree-rs adds an opt-in bounded parallel walker; `-j 1` stays on the streaming
  path. See [ADR 0002](adr/0002-opt-in-parallel-traversal.md).
- **Syscall boundary.** tree-rs uses `openat` + `getdents64` and opens child
  directories with `O_NOFOLLOW`. Upstream uses `opendir`/`readdir` and path
  strings. Successful output is the same for the supported surface, but race
  behavior and descriptor lifetime are different.
- **`d_type` fast path.** tree-rs avoids `lstat` when `d_type` is decisive and
  falls back to `fstatat` for `DT_UNKNOWN` and for options that need metadata.
  Upstream calls `getinfo`/`lstat` for every entry. This is a major reason
  tree-rs is faster, and it is observable only on filesystems with unreliable
  `d_type` or under concurrent mutation.
- **Directory enumeration errors end the directory.** Upstream's `read_dir`
  does not inspect `readdir` errors; tree-rs now treats `getdents64` errors
  the same way, keeping entries already read and continuing the walk. This
  matters for procfs pseudo-directories such as a zombie task's `net`, which
  can return `EINVAL` or `EACCES`. Root/child open failures still produce
  `[error opening dir]`. The parallel path builds the tree first; a fatal parse
  or write error can still abort before rendering earlier entries.
- **Memory shape.** The parallel path retains the full tree; the streaming
  default retains only the current directory and ancestors. [ADR 0002](adr/0002-opt-in-parallel-traversal.md)
  records the trade-off.
- **Readlink failure.** Upstream substitutes the literal
  `[Error reading symbolic link information]`; tree-rs currently treats a
  failed `readlinkat` as no target text. This is a rare failure, but it is a
  real output divergence if it occurs.
- **Supported option subset.** tree-rs alpha supports `-a`, `-d`, `-L`, `-f`,
  `-i`, `-n`, `-C`, `-F`, `-s`, `-h`, `-U`, `-r`, `-j`, `--noreport`,
  `--dirsfirst`, `--sort=name|none`, and `--color`. It does not implement
  `-l`, `--du`, `--prune`, pattern matching, HTML/XML/JSON, or locale
  collation.
- **Byte-order names and UTF-8 graphics.** Names sort by raw bytes, not
  `strcoll`; comparisons are run with `LC_ALL=C.UTF-8`. Connectors are UTF-8,
  not the ASCII charset upstream selects in some locales.
- **Environment color controls.** tree-rs does not implement upstream's
  `NO_COLOR`, `CLICOLOR`, or `CLICOLOR_FORCE` handling. Color is controlled by
  `-C`/`-n`/TTY auto-detection and `--color`.

## Verification

The differential checks used `LC_ALL=C.UTF-8`, stdout written to a file or pipe,
and the same flags for both binaries. They covered:

- default output, hidden entries, depth limits, directories-only mode;
- full paths, inode-only output, byte and human sizes, type suffixes;
- colors, directories-first, reverse, and unsorted order;
- root files, root symlinks (including broken links), missing roots, unreadable
  roots, and non-UTF-8 names;
- the fixture at `-j 2`, `-j 4`, and `-j 8`; `/usr/include` at `-j 1`, `-j 4`,
  and `-j 8`; and the benchmark corpora at `-j 1` plus metadata (`-h`/`-C`)
  comparisons at `-j 1` and `-j 4`.

The automated suite currently has **8 unit tests and 29 integration tests (37
total)**. The Rust checks and the release build are listed in
[STATUS.md](STATUS.md).
