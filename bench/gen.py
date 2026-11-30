#!/usr/bin/env python3
"""Generate deterministic corpora for the tree-rs benchmark."""

from __future__ import annotations

import argparse
import shutil
import sys
from pathlib import Path

DEFAULT_ROOT = Path(__file__).resolve().parent / "corpus"


def empty_file(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT)
    parser.add_argument("--wide", type=int, default=20_000)
    parser.add_argument("--deep", type=int, default=300)
    parser.add_argument("--mixed-dirs", type=int, default=100)
    parser.add_argument("--mixed-files", type=int, default=100)
    parser.add_argument("--force", action="store_true", help="replace an existing corpus")
    args = parser.parse_args()

    root: Path = args.root
    if root.exists():
        if not args.force:
            print(f"{root} already exists; pass --force to replace it", file=sys.stderr)
            return 2
        shutil.rmtree(root)
    root.mkdir(parents=True)
    (root / ".generated").write_text("tree-rs benchmark corpus\n", encoding="utf-8")

    wide = root / "wide"
    wide.mkdir()
    for i in range(args.wide):
        empty_file(wide / f"f{i:05d}.dat")

    deep = root / "deep"
    current = deep
    current.mkdir()
    for i in range(args.deep):
        current = current / f"d{i:03d}"
        current.mkdir()
        empty_file(current / f"f{i:03d}.dat")

    mixed = root / "mixed"
    mixed.mkdir()
    for d in range(args.mixed_dirs):
        directory = mixed / f"dir{d:03d}"
        directory.mkdir()
        for f in range(args.mixed_files):
            empty_file(directory / f"f{f:04d}.dat")

    print(f"generated {root}")
    print(f"  wide:  {args.wide} files")
    print(f"  deep:  {args.deep} nested directories")
    print(f"  mixed: {args.mixed_dirs} dirs x {args.mixed_files} files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
