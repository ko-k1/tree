# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Initial alpha `tree` binary for Linux, built on `openat(2)` and
  `getdents64(2)` with `d_type` fast paths.
- Supported listing options: `-a`, `-d`, `-L`, `-f`, `-i`, `-n`, `-C`, `-F`,
  `-s`, `-h`, `-U`, `-r`, `--noreport`, `--dirsfirst`, `--sort`, and `--color`.
- UTF-8 tree output, color output, byte and human-readable size fields, and
  symlink target display, including target type classification and
  symlink-to-directory counts.
- Root-path handling for missing paths, files, broken symlinks, and symlink
  targets, including upstream-compatible summaries and exit statuses.
- Integration tests for default output, hidden entries, depth limits,
  directories-only mode, full paths, type suffixes, colors, sizes, non-UTF-8
  names, root errors, and usage errors.
- Opt-in bounded parallel traversal via `-j N` / `--jobs N`. It renders after the
  subtree is complete, so output remains deterministic; `-j 1` and the default
  stay on the streaming walker. See `docs/adr/0002-opt-in-parallel-traversal.md`.
- Source-level comparison with upstream `tree` 2.1.0 in `docs/UPSTREAM.md`.
- Deterministic benchmark corpus generator and comparison runner, including
  repeatable extra flags via `--tree-arg`.

### Fixed

- `-d -F` no longer appends a directory `/`; upstream suppresses it under `-d`.
- `--dirsfirst -r` keeps directories grouped before files and reverses only the
  names within each group.
- Human-readable sizes use the correct unit (`1.0K`, not `1.0M`, for 1024
  bytes), and `-h` takes precedence over `-s` regardless of option order.
- Forced color (`-C`) wins over `-n` even when `-n` appears later, matching
  upstream's `force_color` behavior.
- Names and symlink targets now use upstream-style `printit` escaping for
  control bytes and invalid UTF-8 (`\012`, `\377`, and so on) instead of
  writing raw bytes.
- `getdents64` errors end the current directory instead of aborting the whole
  walk, matching upstream's `readdir` behavior. This fixes failed root walks on
  procfs pseudo-directories that return `EINVAL` or `EACCES`.

### Changed

- The default worker count is **1 (sequential streaming)**. Parallel traversal
  is opt-in because plain-output benchmarks did not show a reliable gain.
