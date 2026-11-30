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
- Deterministic benchmark corpus generator and comparison runner.
